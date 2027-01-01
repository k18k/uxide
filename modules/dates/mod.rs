//! Calendar dates and times of day, and the system's pickers for them.
//!
//! They have no time zone: a birthday or "every day at 8:00" is the same
//! everywhere. [`Date::at`] turns a moment into the user's local date.

use std::fmt;
use std::str::FromStr;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uxide_macros::native_module;

use crate::platform::platform;

/// A day in the calendar. Written and stored as `2026-12-25`.
///
/// ```
/// use uxide::prelude::*;
///
/// let day: Date = "2026-12-25".parse().unwrap();
/// assert_eq!((day.year, day.month, day.day), (2026, 12, 25));
/// assert!(day < Date { year: 2027, month: 1, day: 1 });
/// assert!("2026-02-30".parse::<Date>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    /// 1 for January.
    pub month: u32,
    pub day: u32,
}

/// A time of day, to the minute. Written and stored as `08:30`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    /// 0 to 23.
    pub hour: u32,
    pub minute: u32,
}

/// The text is not a date or a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotADate(String);

impl fmt::Display for NotADate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a date like 2026-12-25 or a time like 08:30", self.0)
    }
}

impl std::error::Error for NotADate {}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The local date and time of a moment, or of now.
fn local(at: Option<f64>) -> (Date, Time) {
    let text = platform().local_time(at);
    let (date, time) = text.split_once('T').unwrap_or_default();
    let date = date.parse().unwrap_or(Date { year: 1970, month: 1, day: 1 });
    (date, time.parse().unwrap_or(Time { hour: 0, minute: 0 }))
}

impl Date {
    /// Today, where the user is.
    pub fn today() -> Date {
        local(None).0
    }

    /// The user's local date at a moment, in milliseconds since 1970.
    pub fn at(milliseconds: f64) -> Date {
        local(Some(milliseconds)).0
    }
}

impl Time {
    /// The time now, where the user is.
    pub fn now() -> Time {
        local(None).1
    }

    /// The user's local time at a moment, in milliseconds since 1970.
    pub fn at(milliseconds: f64) -> Time {
        local(Some(milliseconds)).1
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl FromStr for Date {
    type Err = NotADate;

    fn from_str(text: &str) -> Result<Date, NotADate> {
        let read = || -> Option<Date> {
            let mut parts = text.splitn(3, '-');
            let date = Date {
                year: parts.next()?.parse().ok()?,
                month: parts.next()?.parse().ok()?,
                day: parts.next()?.parse().ok()?,
            };
            let valid = (1..=12).contains(&date.month) && (1..=days_in(date.year, date.month)).contains(&date.day);
            valid.then_some(date)
        };
        read().ok_or_else(|| NotADate(text.to_string()))
    }
}

impl FromStr for Time {
    type Err = NotADate;

    /// Seconds are allowed and left out.
    fn from_str(text: &str) -> Result<Time, NotADate> {
        let read = || -> Option<Time> {
            let mut parts = text.split(':');
            let time = Time { hour: parts.next()?.parse().ok()?, minute: parts.next()?.parse().ok()? };
            (time.hour < 24 && time.minute < 60).then_some(time)
        };
        read().ok_or_else(|| NotADate(text.to_string()))
    }
}

macro_rules! stored_as_text {
    ($kind:ty, $format:literal) => {
        impl<W> uxv::Part<W> for $kind {}

        impl uxv::Uxv for $kind {
            fn read(json: uxv::Json<'_>, at: &mut uxv::Check) -> Option<Self> {
                uxv::made::read_text(json, at)
            }

            fn write(&self, out: &mut String) {
                uxv::made::write_as_text(self, out);
            }

            fn schema(_: &mut uxv::Schemas) -> uxv::Json<'static> {
                uxv::of_type("string").with("format", $format)
            }
        }

        impl Serialize for $kind {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $kind {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer)?.parse().map_err(D::Error::custom)
            }
        }
    };
}

stored_as_text!(Date, "date");
stored_as_text!(Time, "time");

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideDates", android = "dev.uxide.Dates", web = "UxideDates", gtk = gtk, windows = windows, mac)]
trait Dates {
    fn pick_date(start: Date) -> Option<Date>;
    fn pick_time(start: Time) -> Option<Time>;
}

/// Lets the user choose a date in the system's calendar, which opens at
/// `start`; `done` runs if they do.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Birthday() -> impl IntoView {
///     let day = signal(Date::today());
///     ux! {
///         Button { on_click: move || pick_date(day.get_untracked(), move |picked| day.set(picked)), "{day}" }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Birthday);
/// # app.click(&app.buttons()[0]);
/// # assert!(app.reply_native("Dates.pickDate", "1990-05-17"));
/// # assert_eq!(app.buttons(), ["1990-05-17"]);
/// ```
pub fn pick_date(start: Date, done: impl FnOnce(Date) + 'static) {
    Dates::pick_date(start).then(|picked| {
        if let Some(picked) = picked {
            done(picked);
        }
    });
}

/// Lets the user choose a time of day; `done` runs if they do.
pub fn pick_time(start: Time, done: impl FnOnce(Time) + 'static) {
    Dates::pick_time(start).then(|picked| {
        if let Some(picked) = picked {
            done(picked);
        }
    });
}

/// The days from 1970 until a date, less than zero before.
#[cfg(any(uxide_gtk, uxide_windows))]
pub(crate) fn days_since_1970(date: Date) -> i64 {
    // Counts from 1 March of the year 0, so that a leap day is the last of its year.
    let year = i64::from(date.year) - i64::from(date.month <= 2);
    let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let shifted_month = (i64::from(date.month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(date.day) - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

/// A moment as a date and time without a time zone, for the tests' platform.
pub(crate) fn utc(milliseconds: f64) -> String {
    let minutes = (milliseconds / 60_000.0).floor() as i64;
    let (days, minute) = (minutes.div_euclid(24 * 60), minutes.rem_euclid(24 * 60));
    // Counts from 1 March of the year 0, so that a leap day is the last of its year.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}", minute / 60, minute % 60)
}

#[cfg(test)]
mod tests {
    use super::utc;

    #[test]
    fn a_moment_has_the_right_calendar_day() {
        assert_eq!(utc(0.0), "1970-01-01T00:00");
        assert_eq!(utc(951_782_400_000.0), "2000-02-29T00:00");
        assert_eq!(utc(1_798_193_100_000.0), "2026-12-25T10:05");
        assert_eq!(utc(-60_000.0), "1969-12-31T23:59");
    }
}
