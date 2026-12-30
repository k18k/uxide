//! The service of Windows that knows where the computer is.

use std::rc::Rc;

use super::{Accuracy, Place};
use crate::module::{Cancel, Reply};
use crate::windows::bindings::{GeolocationAccessStatus, Geolocator, Geoposition, PositionAccuracy};
use crate::windows::from_afar;
use crate::windows::net::{Stops, within, words_of};

/// Asks the user the first time, if the settings of Windows leave it to the programs.
async fn locator(accuracy: Accuracy) -> Result<Geolocator, String> {
    let told = |error: windows_core::Error| words_of(&error);
    if Geolocator::RequestAccessAsync().map_err(told)?.await.map_err(told)? != GeolocationAccessStatus::Allowed {
        return Err("The settings of Windows do not allow it".to_string());
    }
    let locator = Geolocator::new().map_err(told)?;
    let wanted = if accuracy == Accuracy::Exact { PositionAccuracy::High } else { PositionAccuracy::Default };
    locator.SetDesiredAccuracy(wanted).map_err(told)?;
    Ok(locator)
}

fn read(found: &Geoposition) -> windows_core::Result<Place> {
    let place = found.Coordinate()?;
    // What it does not know is missing, or is no number.
    let known = |value: windows_core::Result<f64>| value.ok().filter(|value| value.is_finite());
    Ok(Place {
        latitude: place.Latitude()?,
        longitude: place.Longitude()?,
        accuracy: place.Accuracy()?,
        altitude: known(place.Altitude()),
        speed: known(place.Speed()),
        heading: known(place.Heading()),
        timestamp: place.Timestamp()?.unix_millis() as f64,
    })
}

pub(super) fn current(accuracy: Accuracy, reply: Reply<Result<Place, String>>) {
    const LONGEST: u32 = 30_000;
    crate::tasks::start(async move {
        let found = async {
            let asked = locator(accuracy).await?.GetGeopositionAsync().map_err(|error| words_of(&error))?;
            let _stops = Stops::new(&asked);
            let found = within(LONGEST, asked).await.ok_or("The place was not found in time")?;
            found.and_then(|found| read(&found)).map_err(|error| words_of(&error))
        };
        reply(found.await);
    });
}

pub(super) fn follow(accuracy: Accuracy, reply: Reply<Place>) -> Cancel {
    let running = Rc::new(std::cell::RefCell::new(None));
    let own = running.clone();
    let task = crate::tasks::start(async move {
        let Ok(locator) = locator(accuracy).await else { return };
        let _ = locator.SetReportInterval(1000);
        let found = from_afar(move |place| reply(place));
        let heard = locator.PositionChanged(move |_, change| {
            let place = change.ok().and_then(|change| change.Position()).and_then(|place| read(&place));
            place.into_iter().for_each(&found);
        });
        // It looks for places as long as somebody listens.
        own.replace(heard.ok().map(|heard| (heard, locator)));
    });
    Box::new(move || {
        crate::tasks::stop(task);
        running.take();
    })
}
