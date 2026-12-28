//! What is playing, for the desktop and the keys of a keyboard or a headset:
//! <https://specifications.freedesktop.org/mpris-spec/latest/>.

use std::cell::RefCell;

use uxide::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use super::{act, film};
use crate::module::{Cancel, Reply};
use crate::platform::guard;

const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const INTERFACES: &str = r#"<node>
<interface name="org.mpris.MediaPlayer2">
  <method name="Raise"/><method name="Quit"/>
  <property name="CanQuit" type="b" access="read"/><property name="CanRaise" type="b" access="read"/>
  <property name="HasTrackList" type="b" access="read"/><property name="Identity" type="s" access="read"/>
  <property name="DesktopEntry" type="s" access="read"/>
  <property name="SupportedUriSchemes" type="as" access="read"/>
  <property name="SupportedMimeTypes" type="as" access="read"/>
</interface>
<interface name="org.mpris.MediaPlayer2.Player">
  <method name="Next"/><method name="Previous"/><method name="Pause"/><method name="PlayPause"/>
  <method name="Stop"/><method name="Play"/>
  <method name="Seek"><arg direction="in" name="Offset" type="x"/></method>
  <method name="SetPosition"><arg direction="in" name="TrackId" type="o"/><arg direction="in" name="Position" type="x"/></method>
  <property name="PlaybackStatus" type="s" access="read"/><property name="Rate" type="d" access="read"/>
  <property name="Metadata" type="a{sv}" access="read"/><property name="Volume" type="d" access="read"/>
  <property name="Position" type="x" access="read"/>
  <property name="MinimumRate" type="d" access="read"/><property name="MaximumRate" type="d" access="read"/>
  <property name="CanGoNext" type="b" access="read"/><property name="CanGoPrevious" type="b" access="read"/>
  <property name="CanPlay" type="b" access="read"/><property name="CanPause" type="b" access="read"/>
  <property name="CanSeek" type="b" access="read"/><property name="CanControl" type="b" access="read"/>
</interface></node>"#;

/// What the desktop shows.
struct Now {
    id: u64,
    title: String,
    artist: String,
    link: gio::DBusConnection,
    interfaces: Vec<gio::RegistrationId>,
    name: Option<gio::OwnerId>,
    /// Looks for news. It ends with this, or every new title would leave one behind.
    timer: Option<glib::SourceId>,
    /// What it was told last.
    told: Vec<(&'static str, glib::Variant)>,
}

impl Drop for Now {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        for interface in self.interfaces.drain(..) {
            let _ = self.link.unregister_object(interface);
        }
        if let Some(name) = self.name.take() {
            gio::bus_unown_name(name);
        }
    }
}

thread_local! {
    static NOW: RefCell<Option<Now>> = const { RefCell::new(None) };
    static BUTTONS: RefCell<Vec<(u64, String, Reply<()>)>> = const { RefCell::new(Vec::new()) };
}

pub(in super::super) fn show(id: u64, title: String, artist: String, reply: Reply<()>) {
    let is_there = NOW.with_borrow_mut(|now| {
        let Some(now) = now else { return false };
        (now.id, now.title, now.artist) = (id, title.clone(), artist.clone());
        true
    });
    if !is_there {
        // A desktop without D-Bus has nowhere to show it, and the music plays all the same.
        if let Some(mut now) = begin(id, title, artist) {
            now.timer = Some(glib::timeout_add_local(std::time::Duration::from_millis(250), || {
                tell();
                glib::ControlFlow::Continue
            }));
            NOW.set(Some(now));
        }
    }
    tell();
    reply(());
}

pub(in super::super) fn button(id: u64, name: String, reply: Reply<()>) -> Cancel {
    BUTTONS.with_borrow_mut(|buttons| buttons.push((id, name.clone(), reply)));
    tell();
    Box::new(move || {
        let _ = BUTTONS
            .try_with(|buttons| buttons.borrow_mut().retain(|(own, own_name, _)| (*own, own_name) != (id, &name)));
    })
}

/// This player is closed.
pub(super) fn forget(id: u64) {
    let _ = NOW.try_with(|now| {
        // A player that loads another title comes back at once with `show`.
        let is_it = now.borrow().as_ref().is_some_and(|now| now.id == id);
        if is_it {
            now.take();
        }
    });
}

fn begin(id: u64, title: String, artist: String) -> Option<Now> {
    let link = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let node = gio::DBusNodeInfo::for_xml(INTERFACES).ok()?;
    let mut interfaces = Vec::new();
    for name in ["org.mpris.MediaPlayer2", PLAYER] {
        let interface = node.lookup_interface(name)?;
        let made = link
            .register_object(PATH, &interface)
            .method_call(|_, _, _, _, method, values, call| {
                guard(|| press(method, &values));
                call.return_value(None);
            })
            .property(|_, _, _, _, name| read(name).unwrap_or_else(|| "".to_variant()))
            .build();
        interfaces.push(made.ok()?);
    }
    // A name has only letters, digits and lines in it.
    let own: String =
        crate::app_info().id.chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '_' }).collect();
    let name = gio::bus_own_name_on_connection(
        &link,
        &format!("org.mpris.MediaPlayer2.{own}"),
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    Some(Now { id, title, artist, link, interfaces, name: Some(name), timer: None, told: Vec::new() })
}

fn has(id: u64, name: &str) -> bool {
    BUTTONS.with_borrow(|buttons| buttons.iter().any(|(own, own_name, _)| *own == id && own_name == name))
}

fn microseconds(seconds: f64) -> i64 {
    (seconds * 1e6) as i64
}

fn read(name: &str) -> Option<glib::Variant> {
    let (id, title, artist) =
        NOW.with_borrow(|now| now.as_ref().map(|now| (now.id, now.title.clone(), now.artist.clone())))?;
    let film = film(id);
    let state = film.as_ref().map_or("", |film| film.told.borrow().0);
    Some(match name {
        "CanQuit" | "HasTrackList" => false.to_variant(),
        "CanRaise" | "CanPlay" | "CanPause" | "CanControl" => true.to_variant(),
        "CanSeek" => film.is_some_and(|film| film.pipeline.duration().is_some()).to_variant(),
        "CanGoNext" => has(id, "next").to_variant(),
        "CanGoPrevious" => has(id, "previous").to_variant(),
        "Identity" => glib::application_name().map(String::from).unwrap_or_else(|| crate::app_info().id).to_variant(),
        "DesktopEntry" => crate::app_info().id.to_variant(),
        "SupportedUriSchemes" | "SupportedMimeTypes" => Vec::<String>::new().to_variant(),
        "PlaybackStatus" => match state {
            "playing" => "Playing",
            "ended" | "" => "Stopped",
            _ if film.is_some_and(|film| film.plays.get()) => "Playing",
            _ => "Paused",
        }
        .to_variant(),
        "Rate" => film.map_or(1.0, |film| film.speed.get()).to_variant(),
        "MinimumRate" => 0.25.to_variant(),
        "MaximumRate" => 4.0.to_variant(),
        "Volume" => film.map_or(1.0, |film| film.pipeline.element().property::<f64>("volume")).to_variant(),
        "Position" => microseconds(film.and_then(|film| film.pipeline.position()).unwrap_or_default()).to_variant(),
        "Metadata" => {
            let about = glib::VariantDict::new(None);
            let track = glib::variant::ObjectPath::try_from(format!("{PATH}/track/{id}")).ok()?;
            about.insert_value("mpris:trackid", &track.to_variant());
            about.insert_value("xesam:title", &title.to_variant());
            about.insert_value("xesam:artist", &vec![artist].to_variant());
            if let Some(length) = film.and_then(|film| film.pipeline.duration()) {
                about.insert_value("mpris:length", &microseconds(length).to_variant());
            }
            about.end()
        }
        _ => return None,
    })
}

/// Tells the desktop what is new.
fn tell() {
    let read = |name: &'static str| read(name).map(|value| (name, value));
    let names = ["PlaybackStatus", "Metadata", "CanGoNext", "CanGoPrevious", "CanSeek", "Rate"];
    let values: Vec<_> = names.into_iter().filter_map(read).collect();
    NOW.with_borrow_mut(|now| {
        let Some(now) = now else { return };
        let news = glib::VariantDict::new(None);
        let mut is_new = false;
        for (name, value) in values.iter().filter(|value| !now.told.contains(value)) {
            news.insert_value(name, value);
            is_new = true;
        }
        if !is_new {
            return;
        }
        now.told = values;
        let message = (PLAYER, news.end(), Vec::<String>::new()).to_variant();
        let (properties, change) = ("org.freedesktop.DBus.Properties", "PropertiesChanged");
        let _ = now.link.emit_signal(None, PATH, properties, change, Some(&message));
    });
}

fn press(method: &str, values: &glib::Variant) {
    let Some(id) = NOW.with_borrow(|now| now.as_ref().map(|now| now.id)) else { return };
    let run = |what: &str, value: f64| act(id, what.to_string(), value, std::rc::Rc::new(|()| {}));
    let Some(film) = film(id) else { return };
    let number =
        |index| values.try_child_value(index).and_then(|value| value.get::<i64>()).unwrap_or_default() as f64 / 1e6;
    match method {
        "Raise" => crate::gtk::app_window().iter().for_each(gtk4::prelude::GtkWindowExt::present),
        "Play" => run("play", 0.0),
        "Pause" => run("pause", 0.0),
        "PlayPause" => run(if film.plays.get() { "pause" } else { "play" }, 0.0),
        "Stop" => {
            run("pause", 0.0);
            run("seek", 0.0);
        }
        "Seek" => run("seek", (film.pipeline.position().unwrap_or_default() + number(0)).max(0.0)),
        "SetPosition" => run("seek", number(1)),
        "Next" | "Previous" => {
            let name = method.to_lowercase();
            let wanted: Vec<_> = BUTTONS.with_borrow(|buttons| {
                let own = buttons.iter().filter(|(own, own_name, _)| *own == id && *own_name == name);
                own.map(|(_, _, reply)| reply.clone()).collect()
            });
            wanted.iter().for_each(|reply| reply(()));
        }
        _ => {}
    }
    tell();
}
