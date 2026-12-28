//! Writes numbers and dates with ICU, the library that Android and browsers use for it too.
//!
//! It is on almost every computer with Linux, but the names of its functions end with its version,
//! so the app looks for it when it runs. Without it, everything is written in English.

use std::cell::OnceCell;
use std::ffi::{CString, c_char, c_int, c_void};
use std::ptr::null_mut;

use gtk4::glib;
use serde_json::Value;
use uxide::linux::gtk4;

use crate::dates::{Date, Time};
use crate::module::Reply;

pub(super) fn write(what: Value, reply: Reply<String>) {
    thread_local! {
        static ICU: OnceCell<Option<Icu>> = const { OnceCell::new() };
    }
    let written = ICU.with(|icu| icu.get_or_init(Icu::find).as_ref().and_then(|icu| icu.write(&what)));
    reply(written.unwrap_or_else(|| super::plain(&what)));
}

/// An object of ICU.
type Object = *mut c_void;
type Letters = *const u16;
/// Zero or less means that it has worked.
type Status = *mut c_int;

/// The functions, with the types of ICU's C headers, which have not changed since version 62.
struct Icu {
    number_open: unsafe extern "C" fn(Letters, i32, *const c_char, Status) -> Object,
    number_result: unsafe extern "C" fn(Status) -> Object,
    number_format: unsafe extern "C" fn(Object, f64, Object, Status),
    number_text: unsafe extern "C" fn(Object, *mut u16, i32, Status) -> i32,
    number_result_close: unsafe extern "C" fn(Object),
    number_close: unsafe extern "C" fn(Object),
    patterns_open: unsafe extern "C" fn(*const c_char, Status) -> Object,
    patterns_best: unsafe extern "C" fn(Object, Letters, i32, *mut u16, i32, Status) -> i32,
    patterns_close: unsafe extern "C" fn(Object),
    date_open: unsafe extern "C" fn(c_int, c_int, *const c_char, Letters, i32, Letters, i32, Status) -> Object,
    date_format: unsafe extern "C" fn(Object, f64, *mut u16, i32, *mut c_void, Status) -> i32,
    date_close: unsafe extern "C" fn(Object),
    ago_open: unsafe extern "C" fn(*const c_char, Object, c_int, c_int, Status) -> Object,
    ago_named: unsafe extern "C" fn(Object, f64, c_int, *mut u16, i32, Status) -> i32,
    ago_counted: unsafe extern "C" fn(Object, f64, c_int, *mut u16, i32, Status) -> i32,
    ago_close: unsafe extern "C" fn(Object),
}

/// Runs a function of ICU that writes a text.
fn text(write: impl Fn(*mut u16, i32, Status) -> i32) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut status = 0;
    let length = write(buffer.as_mut_ptr(), buffer.len() as i32, &mut status);
    let written = buffer.get(..usize::try_from(length).ok()?)?;
    (status <= 0).then(|| String::from_utf16_lossy(written))
}

fn letters(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// An object that is closed when it is not needed any more.
struct Open(Object, unsafe extern "C" fn(Object));

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: `open` made it with the function that belongs to this one, and nobody else has it.
        unsafe { (self.1)(self.0) }
    }
}

fn open(close: unsafe extern "C" fn(Object), open: impl Fn(Status) -> Object) -> Option<Open> {
    let mut status = 0;
    let object = open(&mut status);
    (status <= 0 && !object.is_null()).then(|| Open(object, close))
}

impl Icu {
    fn find() -> Option<Icu> {
        #[link(name = "dl")]
        unsafe extern "C" {
            fn dlopen(file: *const c_char, how: c_int) -> *mut c_void;
            fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        const NOW: c_int = 2;
        // The oldest has all functions, and the newest is one of the coming years.
        for version in (63..120).rev() {
            let file = CString::new(format!("libicui18n.so.{version}")).ok()?;
            // SAFETY: the name is a valid C string. The library stays loaded.
            let library = unsafe { dlopen(file.as_ptr(), NOW) };
            if library.is_null() {
                continue;
            }
            macro_rules! function {
                ($name:literal) => {{
                    let name = CString::new(format!("{}_{version}", $name)).ok()?;
                    // SAFETY: the library is open, and the name is a valid C string.
                    let found = unsafe { dlsym(library, name.as_ptr()) };
                    if found.is_null() {
                        return None;
                    }
                    // SAFETY: the function under this name has the type of the field, see `Icu`.
                    #[allow(clippy::missing_transmute_annotations, reason = "the field says it")]
                    unsafe {
                        std::mem::transmute::<*mut c_void, _>(found)
                    }
                }};
            }
            return Some(Icu {
                number_open: function!("unumf_openForSkeletonAndLocale"),
                number_result: function!("unumf_openResult"),
                number_format: function!("unumf_formatDouble"),
                number_text: function!("unumf_resultToString"),
                number_result_close: function!("unumf_closeResult"),
                number_close: function!("unumf_close"),
                patterns_open: function!("udatpg_open"),
                patterns_best: function!("udatpg_getBestPattern"),
                patterns_close: function!("udatpg_close"),
                date_open: function!("udat_open"),
                date_format: function!("udat_format"),
                date_close: function!("udat_close"),
                ago_open: function!("ureldatefmt_open"),
                ago_named: function!("ureldatefmt_format"),
                ago_counted: function!("ureldatefmt_formatNumeric"),
                ago_close: function!("ureldatefmt_close"),
            });
        }
        None
    }

    fn write(&self, what: &Value) -> Option<String> {
        let locale = CString::new(what["locale"].as_str()?).ok()?;
        match what["kind"].as_str()? {
            "date" => {
                let date: Date = serde_json::from_value(what["date"].clone()).ok()?;
                self.date(&locale, what["fields"].as_str()?, moment(date, Time { hour: 0, minute: 0 }))
            }
            "time" => {
                let time: Time = serde_json::from_value(what["time"].clone()).ok()?;
                // `j` is the hour as the country writes it, of 12 or of 24.
                self.date(&locale, "jm", moment(Date { year: 1970, month: 1, day: 1 }, time))
            }
            "ago" => self.ago(&locale, what["value"].as_f64()?, what["unit"].as_str()?),
            kind => self.number(&locale, &skeleton(kind, what), what["value"].as_f64()?),
        }
    }

    fn number(&self, locale: &CString, skeleton: &str, value: f64) -> Option<String> {
        let skeleton = letters(skeleton);
        // SAFETY: the pointers are valid for the lengths given with them, and `locale` is a C string.
        let format = open(self.number_close, |status| unsafe {
            (self.number_open)(skeleton.as_ptr(), skeleton.len() as i32, locale.as_ptr(), status)
        })?;
        // SAFETY: it only takes the place for the status.
        let result = open(self.number_result_close, |status| unsafe { (self.number_result)(status) })?;
        text(|buffer, length, status| {
            // SAFETY: both objects are open, and the buffer has the given length.
            unsafe {
                (self.number_format)(format.0, value, result.0, status);
                (self.number_text)(result.0, buffer, length, status)
            }
        })
    }

    /// `at` is in milliseconds since 1970 in UTC.
    fn date(&self, locale: &CString, fields: &str, at: f64) -> Option<String> {
        const NONE: c_int = -1;
        const SHORT: c_int = 3;
        const PATTERN: c_int = -2;
        let (mut styles, mut pattern) = ((NONE, SHORT), Vec::new());
        if fields != "short" {
            // SAFETY: `locale` is a C string.
            let patterns =
                open(self.patterns_close, |status| unsafe { (self.patterns_open)(locale.as_ptr(), status) })?;
            let skeleton = letters(fields);
            // SAFETY: the object is open, and the pointers are valid for the lengths given with them.
            let best = text(|buffer, length, status| unsafe {
                (self.patterns_best)(patterns.0, skeleton.as_ptr(), skeleton.len() as i32, buffer, length, status)
            })?;
            (styles, pattern) = ((PATTERN, PATTERN), letters(&best));
        }
        let zone = letters("UTC");
        // SAFETY: the pointers are valid for the lengths given with them, and `locale` is a C string.
        let format = open(self.date_close, |status| unsafe {
            let (zone, pattern) = ((zone.as_ptr(), zone.len() as i32), (pattern.as_ptr(), pattern.len() as i32));
            (self.date_open)(styles.0, styles.1, locale.as_ptr(), zone.0, zone.1, pattern.0, pattern.1, status)
        })?;
        // SAFETY: the object is open, the buffer has the given length, and null leaves the position out.
        text(|buffer, length, status| unsafe { (self.date_format)(format.0, at, buffer, length, null_mut(), status) })
    }

    fn ago(&self, locale: &CString, value: f64, unit: &str) -> Option<String> {
        const LONG: c_int = 0;
        const AS_IT_IS: c_int = 256;
        let number = match unit {
            "year" => 0,
            "month" => 2,
            "week" => 3,
            "day" => 4,
            "hour" => 5,
            "minute" => 6,
            _ => 7,
        };
        // SAFETY: `locale` is a C string, and null asks for the usual format of numbers.
        let format = open(self.ago_close, |status| unsafe {
            (self.ago_open)(locale.as_ptr(), null_mut(), LONG, AS_IT_IS, status)
        })?;
        // "Yesterday" and "now", but "1 week ago": the last week is another one.
        let is_named = unit == "day" || (unit == "second" && value == 0.0);
        let write = if is_named { self.ago_named } else { self.ago_counted };
        // SAFETY: the object is open, and the buffer has the given length.
        text(|buffer, length, status| unsafe { write(format.0, value, number, buffer, length, status) })
    }
}

/// Milliseconds since 1970, as if the clock showed UTC.
fn moment(date: Date, time: Time) -> f64 {
    let made = glib::DateTime::from_utc(date.year, date.month as i32, date.day as i32, 0, 0, 0.0);
    let day = made.map_or(0.0, |moment| moment.to_unix() as f64);
    (day + f64::from(time.hour * 3600 + time.minute * 60)) * 1000.0
}

/// What to write, in ICU's language for it.
fn skeleton(kind: &str, what: &Value) -> String {
    let currency = what["currency"].as_str().map(|code| format!("currency/{code}")).unwrap_or_default();
    match (kind, what["places"].as_u64()) {
        ("percent", _) => "percent scale/100 precision-integer".to_string(),
        ("currency", _) => currency,
        ("compact", _) if currency.is_empty() => "compact-short".to_string(),
        ("compact", _) => format!("compact-short {currency} @##"),
        (_, Some(0)) => "precision-integer".to_string(),
        (_, Some(places)) => format!(".{}", "0".repeat(places as usize)),
        (_, None) => ".###".to_string(),
    }
}
