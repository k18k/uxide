//! Numbers, amounts and dates the way the user is used to them.
//!
//! The system writes them, so an app does not carry the rules of every country.
//! They follow the user's region where it goes with [`language`]:
//! an app in Polish writes `12 345,67 zł`, and one that has only English texts
//! stays English on a Polish phone.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Invoice(total: f64, due: Date) -> impl IntoView {
//!     let (total, due) = (format::currency(total, "EUR"), format::date(due));
//!     ux! { Text { "{total}, due {due}" } }
//! }
//! # let due = Date { year: 2026, month: 12, day: 25 };
//! # let app = uxide::headless::Headless::mount(move || ux! { Invoice { total: 1234.5, due: due } });
//! # assert_eq!(app.texts(), ["€1,234.50, due Dec 25, 2026"]);
//! ```
//!
//! Tests write everything as in the United States, whatever the locale is.

use std::cell::RefCell;
use std::rc::Rc;

use uxide_macros::native_module;
use uxv::{Json, json};

use crate::dates::{Date, Time};
use crate::{language, locale};

#[cfg(any(uxide_gtk, uxide_windows))]
mod icu;

#[native_module(ios = "UxideFormats", android = "dev.uxide.Formats", web = "UxideFormats", gtk = icu, windows = icu, mac)]
trait Formats {
    /// Answers at once, on every platform.
    fn write(what: Json<'static>) -> String;
}

/// Anything that can be written as a number.
pub trait Number {
    fn number(self) -> f64;
}

macro_rules! numbers {
    ($($number:ty)*) => {
        $(impl Number for $number {
            #[allow(clippy::cast_lossless)]
            fn number(self) -> f64 {
                self as f64
            }
        })*
    };
}

numbers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize f32 f64);

fn write(what: Json<'static>) -> String {
    let language = language();
    let own = locale();
    // The region of the user, if it is about the language of the app.
    let fits = own.split(['-', '_']).next().is_some_and(|main| language.split('-').next() == Some(main));
    let what = what.with("locale", if fits { own.replace('_', "-") } else { language.to_string() });
    let written = Rc::new(RefCell::new(String::new()));
    let target = written.clone();
    Formats::write(what).then(move |text| {
        target.replace(text);
    });
    written.take()
}

/// A number with up to three decimals: `12,345.678`.
pub fn number(value: impl Number) -> String {
    write(json!({ "kind": "number", "value": value.number() }))
}

/// A number with exactly this many decimals: `decimal(2, 1)` is `2.0`.
pub fn decimal(value: impl Number, places: u32) -> String {
    write(json!({ "kind": "number", "value": value.number(), "places": places }))
}

/// A share: `percent(0.256)` is `26%`.
pub fn percent(share: f64) -> String {
    write(json!({ "kind": "percent", "value": share }))
}

/// An amount of money, with the code of the currency: `currency(12.5, "EUR")` is
/// `€12.50`, or `12,50 €`.
pub fn currency(amount: impl Number, code: &str) -> String {
    write(json!({ "kind": "currency", "value": amount.number(), "currency": code }))
}

/// A large number for tight places: `21.7K`, or `21,7 tys.`
pub fn compact(value: impl Number) -> String {
    write(json!({ "kind": "compact", "value": value.number() }))
}

/// A large amount for tight places: `€21.7K`, or `21,7 tys. €`.
pub fn compact_currency(amount: impl Number, code: &str) -> String {
    write(json!({ "kind": "compact", "value": amount.number(), "currency": code }))
}

/// How much of a date to write; see [`date_as`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateStyle {
    /// `12/25/26`
    Short,
    /// `Dec 25, 2026`
    Medium,
    /// `December 25, 2026`
    Long,
    /// `Friday, December 25, 2026`
    Full,
    /// `Dec 25`
    DayMonth,
    /// `December 2026`
    MonthYear,
    /// `December`
    Month,
    /// `Dec`
    ShortMonth,
    /// `Friday`
    Weekday,
    /// `Fri`
    ShortWeekday,
}

/// A date: `Dec 25, 2026`, or `25 gru 2026`.
pub fn date(date: Date) -> String {
    date_as(date, DateStyle::Medium)
}

/// A date with more or less in it: `date_as(day, DateStyle::Weekday)` is `Friday`.
pub fn date_as(date: Date, style: DateStyle) -> String {
    // The fields that the systems have in common names for.
    let fields = match style {
        DateStyle::Short => "short",
        DateStyle::Medium => "yMMMd",
        DateStyle::Long => "yMMMMd",
        DateStyle::Full => "yMMMMEEEEd",
        DateStyle::DayMonth => "MMMd",
        DateStyle::MonthYear => "yMMMM",
        DateStyle::Month => "LLLL",
        DateStyle::ShortMonth => "LLL",
        DateStyle::Weekday => "cccc",
        DateStyle::ShortWeekday => "ccc",
    };
    write(json!({ "kind": "date", "date": date, "fields": fields }))
}

/// A time of day: `5:30 PM`, or `17:30`.
pub fn time(time: Time) -> String {
    write(json!({ "kind": "time", "time": time }))
}

// ---------------------------------------------------------------------------
// In tests
// ---------------------------------------------------------------------------

/// A space that does not break the line.
const FIXED_SPACE: char = '\u{a0}';

fn grouped(value: f64, least: usize, most: usize) -> String {
    let text = format!("{:.most$}", value.abs());
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let mut decimals = decimals.to_string();
    while decimals.len() > least && decimals.ends_with('0') {
        decimals.pop();
    }
    let digits: Vec<char> = whole.chars().collect();
    let groups: Vec<String> = digits.rchunks(3).rev().map(|group| group.iter().collect()).collect();
    let is_zero = !text.contains(|digit: char| digit.is_ascii_digit() && digit != '0');
    let sign = if value < 0.0 && !is_zero { "-" } else { "" };
    let point = if decimals.is_empty() { "" } else { "." };
    format!("{sign}{}{point}{decimals}", groups.join(","))
}

/// What a test writes, without a system to ask.
pub(crate) fn plain(what: &Json<'_>) -> String {
    let value = what["value"].as_number::<f64>().unwrap_or_default();
    let symbol = what["currency"].as_text().map(|code| match code {
        "EUR" => "€".to_string(),
        "USD" => "$".to_string(),
        "GBP" => "£".to_string(),
        "JPY" => "¥".to_string(),
        code => format!("{code}{FIXED_SPACE}"),
    });
    let with_symbol = |text: String| match (&symbol, text.strip_prefix('-')) {
        (Some(symbol), Some(text)) => format!("-{symbol}{text}"),
        (Some(symbol), None) => format!("{symbol}{text}"),
        (None, _) => text,
    };
    match what["kind"].as_text().unwrap_or_default() {
        "percent" => format!("{}%", grouped(value * 100.0, 0, 0)),
        "currency" => {
            let places = if what["currency"] == "JPY" { 0 } else { 2 };
            with_symbol(grouped(value, places, places))
        }
        "compact" => {
            let (size, letter) = [(1e9, "B"), (1e6, "M"), (1e3, "K")]
                .into_iter()
                .find(|(size, _)| value.abs() >= *size)
                .unwrap_or((1.0, ""));
            let small = value / size;
            with_symbol(format!("{}{letter}", grouped(small, 0, usize::from(small.abs() < 100.0))))
        }
        "ago" => english_ago(value, what["unit"].as_text().unwrap_or_default()),
        "date" => {
            let date: Date = crate::data::told_value(what["date"].clone()).unwrap_or_else(|_| Date::at(0.0));
            english(date, what["fields"].as_text().unwrap_or_default())
        }
        "time" => {
            let time: Time = crate::data::told_value(what["time"].clone()).unwrap_or(Time { hour: 0, minute: 0 });
            let half = if time.hour < 12 { "AM" } else { "PM" };
            format!("{}:{:02} {half}", (time.hour + 11) % 12 + 1, time.minute)
        }
        _ => match what["places"].as_number::<u64>() {
            Some(places) => grouped(value, places as usize, places as usize),
            None => grouped(value, 0, 3),
        },
    }
}

fn english(date: Date, fields: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let Date { year, month, day } = date;
    let position = (month as usize + 11) % 12;
    let name = MONTHS[position];
    // After Sakamoto: the years count from March, so that a leap day is last.
    let shifted = if month < 3 { year - 1 } else { year };
    let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][position];
    let days = shifted + shifted.div_euclid(4) - shifted.div_euclid(100) + shifted.div_euclid(400);
    let weekday = DAYS[(days + offset + day as i32).rem_euclid(7) as usize];
    match fields {
        "short" => format!("{month}/{day}/{:02}", year.rem_euclid(100)),
        "yMMMMd" => format!("{name} {day}, {year}"),
        "yMMMMEEEEd" => format!("{weekday}, {name} {day}, {year}"),
        "MMMd" => format!("{} {day}", &name[..3]),
        "yMMMM" => format!("{name} {year}"),
        "LLLL" => name.to_string(),
        "LLL" => name[..3].to_string(),
        "cccc" => weekday.to_string(),
        "ccc" => weekday[..3].to_string(),
        _ => format!("{} {day}, {year}", &name[..3]),
    }
}

/// How long ago something was, or how soon it will be, from milliseconds like
/// those of [`timestamp`](crate::timestamp): `now`, `4 minutes ago`,
/// `yesterday`, `in 3 weeks`, in the language of the app.
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| "");
/// # app.set_time(1_782_000_000_000.0);
/// assert_eq!(format::ago(timestamp() - 250_000.0), "4 minutes ago");
/// ```
///
/// The text stays as it is while time goes on. To let it follow, read a signal
/// that changes every minute in the same closure.
pub fn ago(milliseconds: f64) -> String {
    const DAY: f64 = 24.0 * 60.0;
    let now = crate::timestamp();
    let passed = (milliseconds - now) / 60_000.0;
    // What comes in three hours less a moment comes in three hours.
    let passed = if passed > 0.0 { passed + 0.5 } else { passed };
    let (value, unit) = match passed.abs() {
        minutes if minutes < 1.0 => (0.0, "second"),
        minutes if minutes < 60.0 => (passed, "minute"),
        minutes if minutes < DAY => (passed / 60.0, "hour"),
        minutes if minutes < 30.0 * DAY => {
            // "Yesterday" is about the calendar, not about 24 hours.
            let days = f64::from(day_number(Date::at(milliseconds)) - day_number(Date::at(now)));
            if days.abs() < 7.0 { (days, "day") } else { (days / 7.0, "week") }
        }
        minutes if minutes < 365.0 * DAY => (passed / DAY / 30.0, "month"),
        _ => (passed / DAY / 365.0, "year"),
    };
    write(json!({ "kind": "ago", "value": value.trunc(), "unit": unit }))
}

/// Counts the days from one date to another.
fn day_number(date: Date) -> i32 {
    // The years count from March, so that a leap day is last.
    let (year, month) = if date.month < 3 { (date.year - 1, date.month + 9) } else { (date.year, date.month - 3) };
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leap_days + (month as i32 * 153 + 2) / 5 + date.day as i32
}

fn english_ago(value: f64, unit: &str) -> String {
    match (value as i64, unit) {
        (0, _) => "now".to_string(),
        (-1, "day") => "yesterday".to_string(),
        (1, "day") => "tomorrow".to_string(),
        (count, unit) => {
            let words = format!("{} {unit}{}", count.abs(), if count.abs() == 1 { "" } else { "s" });
            if count < 0 { format!("{words} ago") } else { format!("in {words}") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;

    #[test]
    fn numbers_and_dates_are_written_for_people() {
        let _app = Headless::mount(|| "");
        let numbers = [number(1_234_567), number(0.5), number(-12.3456), decimal(2, 1), percent(0.256)];
        assert_eq!(numbers, ["1,234,567", "0.5", "-12.346", "2.0", "26%"]);
        assert_eq!(
            [currency(-1234.5, "EUR"), currency(5, "PLN").replace(FIXED_SPACE, "_")],
            ["-€1,234.50", "PLN_5.00"]
        );
        assert_eq!([compact(999), compact(21_700), compact_currency(1_200_000.0, "USD")], ["999", "21.7K", "$1.2M"]);
        let day = Date { year: 2026, month: 12, day: 25 };
        assert_eq!([date(day), date_as(day, DateStyle::Full)], ["Dec 25, 2026", "Friday, December 25, 2026"]);
        assert_eq!(date_as(Date { year: 2024, month: 2, day: 29 }, DateStyle::Weekday), "Thursday");
        assert_eq!(time(Time { hour: 0, minute: 5 }), "12:05 AM");
    }

    #[test]
    fn times_are_told_from_now() {
        let app = Headless::mount(|| "");
        let noon = 1_782_000_000_000.0;
        app.set_time(noon);
        let hours = |hours: f64| ago(noon + hours * 3_600_000.0);
        assert_eq!(
            [hours(-0.01), hours(-0.02), hours(-1.9), hours(0.5)],
            ["now", "1 minute ago", "1 hour ago", "in 30 minutes"]
        );
        assert_eq!([hours(-24.0), hours(24.0), hours(-72.0)], ["yesterday", "tomorrow", "3 days ago"]);
        assert_eq!(
            [hours(-24.0 * 8.0), hours(24.0 * 70.0), hours(-24.0 * 800.0)],
            ["1 week ago", "in 2 months", "2 years ago"]
        );
        let days = |year, month, day| day_number(Date { year, month, day });
        assert_eq!([days(2024, 3, 1) - days(2024, 2, 28), days(2027, 1, 1) - days(2026, 12, 31)], [2, 1]);
    }
}
