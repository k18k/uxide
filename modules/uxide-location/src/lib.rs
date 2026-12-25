#![doc = include_str!("../README.md")]

use serde::{Deserialize, Serialize};
use uxide::native_module;

/// How exact a place has to be. The more exact, the longer it takes and the more
/// of the battery it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Accuracy {
    /// A few kilometers: for the weather.
    City,
    /// About a hundred meters: for what is near.
    Block,
    /// As exact as the device can: for the way somewhere.
    Exact,
}

/// A place on the earth, and how it is known.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    /// The real place is probably within this many meters.
    pub accuracy: f64,
    /// Meters above the sea.
    #[serde(default)]
    pub altitude: Option<f64>,
    /// Meters in a second.
    #[serde(default)]
    pub speed: Option<f64>,
    /// Where the user is going, in degrees from the north to the right.
    #[serde(default)]
    pub heading: Option<f64>,
    /// When, in milliseconds since 1970.
    #[serde(default)]
    pub timestamp: f64,
}

impl Place {
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Place { latitude, longitude, ..Place::default() }
    }

    /// The way over the ground in meters, on a round earth: up to 0.5% off.
    pub fn distance_to(&self, other: &Place) -> f64 {
        const RADIUS: f64 = 6_371_000.0;
        let (from, to) = (self.latitude.to_radians(), other.latitude.to_radians());
        let north = ((to - from) / 2.0).sin().powi(2);
        let east = ((other.longitude - self.longitude).to_radians() / 2.0).sin().powi(2);
        2.0 * RADIUS * (north + from.cos() * to.cos() * east).sqrt().min(1.0).asin()
    }
}

/// Where the user is.
#[native_module(ios = "UxideLocation", android = "uxide.location.Location", web = "UxideLocation")]
pub trait Location {
    /// The place now. Asks the user for the permission if the app does not have it.
    fn current(accuracy: Accuracy) -> Result<Place, String>;
    /// Every new place, while the screen is shown. Nothing comes without the
    /// permission; `current` says why.
    fn follow(accuracy: Accuracy) -> Events<Place>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_follows_the_ground() {
        let (warsaw, krakow) = (Place::new(52.2297, 21.0122), Place::new(50.0647, 19.9450));
        assert!((warsaw.distance_to(&krakow) - 252_000.0).abs() < 1000.0);
        assert_eq!(warsaw.distance_to(&warsaw), 0.0);
        // Over the line where the date changes.
        assert!(Place::new(0.0, 179.5).distance_to(&Place::new(0.0, -179.5)) < 112_000.0);
    }

    #[test]
    fn a_test_says_where_the_user_is() {
        use uxide::prelude::*;
        let app = uxide::headless::Headless::mount(|| {
            let text = signal(String::new());
            Location::follow(Accuracy::Exact).each(move |place| text.set(format!("{}", place.latitude)));
            ux! { Text { text: text } }
        });
        app.reply_native("Location.follow", Place::new(52.0, 21.0));
        app.reply_native("Location.follow", Place::new(53.0, 21.0));
        assert_eq!(app.texts(), ["53"]);
    }
}
