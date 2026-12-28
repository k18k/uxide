//! GeoClue, the service of the desktop that knows where the computer is. It is asked over D-Bus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use super::{Accuracy, Place};
use crate::module::{Cancel, Reply};

const SERVICE: &str = "org.freedesktop.GeoClue2";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";

type Path = glib::variant::ObjectPath;

/// Asks for places until it is dropped.
struct Watch {
    link: gio::DBusConnection,
    client: Path,
    signal: Option<gio::SignalSubscription>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.signal.take());
        let gone = Some(&(self.client.clone(),).to_variant());
        let (path, name) = ("/org/freedesktop/GeoClue2/Manager", "org.freedesktop.GeoClue2.Manager");
        let flags = gio::DBusCallFlags::NONE;
        self.link.call(
            Some(SERVICE),
            path,
            name,
            "DeleteClient",
            gone,
            None,
            flags,
            -1,
            gio::Cancellable::NONE,
            |_| {},
        );
    }
}

fn why(error: &glib::Error) -> String {
    match gio::DBusError::remote_error(error).as_deref() {
        Some("org.freedesktop.DBus.Error.ServiceUnknown") => {
            "This computer does not know where it is: it has no GeoClue".to_string()
        }
        Some("org.freedesktop.DBus.Error.AccessDenied") => "The user does not allow it".to_string(),
        _ => error.message().to_string(),
    }
}

async fn call(
    link: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    values: Option<&glib::Variant>,
) -> Result<glib::Variant, String> {
    let flags = gio::DBusCallFlags::NONE;
    link.call_future(Some(SERVICE), path, interface, method, values, None, flags, -1).await.map_err(|error| why(&error))
}

async fn read(link: &gio::DBusConnection, path: &str) -> Result<Place, String> {
    let of = Some(&("org.freedesktop.GeoClue2.Location",).to_variant()).cloned();
    let all = call(link, path, "org.freedesktop.DBus.Properties", "GetAll", of.as_ref()).await?;
    let all = glib::VariantDict::new(Some(&all.child_value(0)));
    let number = |name: &str| all.lookup::<f64>(name).ok().flatten();
    // What it does not know is less than anything that is possible.
    let known = |name: &str, least: f64| number(name).filter(|value| *value >= least);
    let time = all.lookup::<(u64, u64)>("Timestamp").ok().flatten();
    Ok(Place {
        latitude: number("Latitude").ok_or("The place has no latitude")?,
        longitude: number("Longitude").ok_or("The place has no longitude")?,
        accuracy: number("Accuracy").unwrap_or_default(),
        altitude: known("Altitude", -20_000.0),
        speed: known("Speed", 0.0),
        heading: known("Heading", 0.0),
        timestamp: time.map_or(0.0, |(seconds, micros)| seconds as f64 * 1000.0 + micros as f64 / 1000.0),
    })
}

/// Starts to ask; `found` gets every place.
async fn watch(accuracy: Accuracy, found: Rc<dyn Fn(Result<Place, String>)>) -> Result<Watch, String> {
    let link = gio::bus_get_future(gio::BusType::System).await.map_err(|error| why(&error))?;
    let (path, manager) = ("/org/freedesktop/GeoClue2/Manager", "org.freedesktop.GeoClue2.Manager");
    // Of its own, so that two that ask do not disturb each other.
    let client = call(&link, path, manager, "CreateClient", None).await?;
    let client = client.child_value(0).get::<Path>().ok_or("GeoClue gave no client")?;
    let mut watch = Watch { link: link.clone(), client: client.clone(), signal: None };
    let level: u32 = match accuracy {
        Accuracy::City => 4,
        Accuracy::Block => 6,
        Accuracy::Exact => 8,
    };
    for (name, value) in
        [("DesktopId", crate::app_info().id.to_variant()), ("RequestedAccuracyLevel", level.to_variant())]
    {
        let values = (CLIENT, name, glib::Variant::from_variant(&value)).to_variant();
        call(&link, client.as_str(), "org.freedesktop.DBus.Properties", "Set", Some(&values)).await?;
    }
    let flags = gio::DBusSignalFlags::NONE;
    let seen = link.clone();
    watch.signal = Some(link.subscribe_to_signal(
        Some(SERVICE),
        Some(CLIENT),
        Some("LocationUpdated"),
        Some(client.as_str()),
        None,
        flags,
        move |signal| {
            let Some(place) = signal.parameters.child_value(1).get::<Path>() else { return };
            let (link, found) = (seen.clone(), found.clone());
            glib::spawn_future_local(async move { found(read(&link, place.as_str()).await) });
        },
    ));
    call(&link, client.as_str(), CLIENT, "Start", None).await?;
    Ok(watch)
}

pub(super) fn current(accuracy: Accuracy, reply: Reply<Result<Place, String>>) {
    let running = Rc::new(RefCell::new(None));
    let is_done = Rc::new(Cell::new(false));
    let end: Rc<dyn Fn(Result<Place, String>)> = Rc::new({
        let (running, is_done) = (running.clone(), is_done.clone());
        move |answer| {
            if !is_done.replace(true) {
                running.take();
                reply(answer);
            }
        }
    });
    glib::timeout_add_local_once(Duration::from_secs(30), {
        let end = end.clone();
        move || end(Err("The place was not found in time".to_string()))
    });
    glib::spawn_future_local(async move {
        match watch(accuracy, end.clone()).await {
            // It may have answered before this.
            Ok(watch) if !is_done.get() => drop(running.replace(Some(watch))),
            Ok(_) => {}
            Err(reason) => end(Err(reason)),
        }
    });
}

pub(super) fn follow(accuracy: Accuracy, reply: Reply<Place>) -> Cancel {
    let running = Rc::new(RefCell::new(None));
    let is_over = Rc::new(Cell::new(false));
    let own = (running.clone(), is_over.clone());
    glib::spawn_future_local(async move {
        let found = Rc::new(move |place: Result<Place, String>| place.into_iter().for_each(|place| reply(place)));
        if let Ok(watch) = watch(accuracy, found).await
            && !own.1.get()
        {
            own.0.replace(Some(watch));
        }
    });
    Box::new(move || {
        is_over.set(true);
        running.take();
    })
}
