//! Where the user is, once or while they move.
//!
//! ```
//! use uxide::location::{Accuracy, Location};
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Here() -> impl IntoView {
//!     let text = signal(String::new());
//!     ux! {
//!         View {
//!             Button {
//!                 on_click: async move || match Location::current(Accuracy::Block).await {
//!                     Ok(place) => text.set(format!("{:.3}, {:.3}", place.latitude, place.longitude)),
//!                     Err(error) => text.set(error),
//!                 },
//!                 "Where am I?"
//!             }
//!             Text { text: text }
//!         }
//!     }
//! }
//! # let app = uxide::headless::Headless::mount(Here);
//! # app.click("Where am I?");
//! # app.reply_native("Location.current", uxide::location::Place::new(52.0, 21.0));
//! # assert_eq!(app.texts(), ["52.000, 21.000"]);
//! ```

use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use uxide_macros::native_module;

use crate::module::Call;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// How exact a place has to be. The more exact, the longer it takes and the more
/// of the battery it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accuracy {
    /// A few kilometers: for the weather.
    City,
    /// About a hundred meters: for what is near.
    Block,
    /// As exact as the device can: for the way somewhere.
    Exact,
}

/// A place on the earth, and how it is known.
#[derive(Debug, Clone, Copy, PartialEq, Default, uxv::Uxv)]
#[uxv(loose)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    /// The real place is probably within this many meters.
    pub accuracy: f64,
    /// Meters above the sea.
    pub altitude: Option<f64>,
    /// Meters in a second.
    pub speed: Option<f64>,
    /// Where the user is going, in degrees from the north to the right.
    pub heading: Option<f64>,
    /// When, in milliseconds since 1970.
    pub timestamp: f64,
}

impl Serialize for Accuracy {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{self:?}"))
    }
}

impl Serialize for Place {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut place = serializer.serialize_struct("Place", 7)?;
        place.serialize_field("latitude", &self.latitude)?;
        place.serialize_field("longitude", &self.longitude)?;
        place.serialize_field("accuracy", &self.accuracy)?;
        place.serialize_field("altitude", &self.altitude)?;
        place.serialize_field("speed", &self.speed)?;
        place.serialize_field("heading", &self.heading)?;
        place.serialize_field("timestamp", &self.timestamp)?;
        place.end()
    }
}

impl<'de> Deserialize<'de> for Place {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let needed =
            |name| value[name].as_f64().ok_or_else(|| serde::de::Error::custom(format!("a place without `{name}`")));
        Ok(Place {
            latitude: needed("latitude")?,
            longitude: needed("longitude")?,
            accuracy: needed("accuracy")?,
            altitude: value["altitude"].as_f64(),
            speed: value["speed"].as_f64(),
            heading: value["heading"].as_f64(),
            timestamp: value["timestamp"].as_f64().unwrap_or_default(),
        })
    }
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

/// The place now, to about a hundred meters: [`Location::current`] with
/// [`Accuracy::Block`].
///
/// ```
/// # async fn show() -> Result<(), String> {
/// let place = uxide::location::current().await?;
/// # Ok(()) }
/// ```
pub fn current() -> Call<Location, Result<Place, String>> {
    Location::current(Accuracy::Block)
}

/// Where the user is.
#[native_module(ios = "UxideLocation", android = "dev.uxide.Location", web = "UxideLocation", gtk = gtk, windows = windows, mac)]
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
    use crate::headless::Headless;
    use crate::prelude::*;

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
        let app = Headless::mount(|| {
            let text = signal(String::new());
            Location::follow(Accuracy::Exact).each(move |place| text.set(format!("{}", place.latitude)));
            ux! { Text { text: text } }
        });
        app.reply_native("Location.follow", Place::new(52.0, 21.0));
        app.reply_native("Location.follow", Place::new(53.0, 21.0));
        assert_eq!(app.texts(), ["53"]);
    }
}
