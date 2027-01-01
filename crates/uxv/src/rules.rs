//! The rules that come with uxv.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Debug;

use crate::errors::Check;

/// What `min` and `max` are about: the characters of a text, the value of a number, the items of a list. Nothing
/// of an `Option` that is `None`.
#[diagnostic::on_unimplemented(
    message = "`min` and `max` say nothing about `{Self}`",
    label = "has no size",
    note = "they are for texts, numbers, lists and maps. Write a function for anything else: `#[uxv(rule = a_function)]`"
)]
pub trait Measured {
    type Size: PartialOrd + Debug;
    /// The codes for too little and too much.
    const CODES: (&'static str, &'static str);

    fn size(&self) -> Option<Self::Size>;
}

const LENGTH: (&str, &str) = ("minLength", "maxLength");
const ITEMS: (&str, &str) = ("minItems", "maxItems");

macro_rules! texts {
    ($($text:ty),*) => {$(
        impl Measured for $text {
            type Size = usize;
            const CODES: (&'static str, &'static str) = LENGTH;

            fn size(&self) -> Option<usize> {
                Some(self.chars().count())
            }
        }

        impl Textual for $text {
            fn text(&self) -> Option<&str> {
                Some(self)
            }
        }
    )*};
}
texts!(String, Cow<'_, str>);

macro_rules! numbers {
    ($($number:ident),*) => {$(
        impl Measured for $number {
            type Size = $number;
            const CODES: (&'static str, &'static str) = ("minimum", "maximum");

            fn size(&self) -> Option<$number> {
                Some(*self)
            }
        }
    )*};
}
numbers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64);

macro_rules! many {
    ($($many:ident<$($name:ident),+>),*) => {$(
        impl<$($name),+> Measured for $many<$($name),+> {
            type Size = usize;
            const CODES: (&'static str, &'static str) = ITEMS;

            fn size(&self) -> Option<usize> {
                Some(self.len())
            }
        }
    )*};
}
many!(Vec<T>, VecDeque<T>, BTreeSet<T>, HashSet<T, S>, BTreeMap<K, V>, HashMap<K, V, S>);

impl<T: Measured> Measured for Option<T> {
    type Size = T::Size;
    const CODES: (&'static str, &'static str) = T::CODES;

    fn size(&self) -> Option<T::Size> {
        self.as_ref().and_then(T::size)
    }
}

impl<T: Measured> Measured for Box<T> {
    type Size = T::Size;
    const CODES: (&'static str, &'static str) = T::CODES;

    fn size(&self) -> Option<T::Size> {
        (**self).size()
    }
}

pub fn min<T: Measured>(value: &T, limit: T::Size, at: &mut Check) {
    if value.size().is_some_and(|size| size < limit) {
        at.issue(T::CODES.0, Some(format!("{limit:?}").into()));
    }
}

pub fn max<T: Measured>(value: &T, limit: T::Size, at: &mut Check) {
    if value.size().is_some_and(|size| size > limit) {
        at.issue(T::CODES.1, Some(format!("{limit:?}").into()));
    }
}

/// The names of the limits in JSON Schema, for a type.
pub const fn codes<T: Measured>() -> (&'static str, &'static str) {
    T::CODES
}

/// What `email` and the other forms look at.
#[diagnostic::on_unimplemented(message = "this rule is for a text, and `{Self}` is none", label = "is no text")]
pub trait Textual {
    fn text(&self) -> Option<&str>;
}

impl<T: Textual> Textual for Option<T> {
    fn text(&self) -> Option<&str> {
        self.as_ref().and_then(T::text)
    }
}

/// A rule for every item, with `#[uxv(each(…))]`.
pub trait Items {
    type Item;
    fn each<'a>(&'a self, run: impl FnMut(usize, &'a Self::Item))
    where
        Self::Item: 'a;
}

macro_rules! items {
    ($($many:ident<$($name:ident),+>),*) => {$(
        impl<$($name),+> Items for $many<$($name),+> {
            type Item = T;

            fn each<'a>(&'a self, mut run: impl FnMut(usize, &'a T))
            where
                T: 'a,
            {
                self.iter().enumerate().for_each(|(index, item)| run(index, item));
            }
        }
    )*};
}
items!(Vec<T>, VecDeque<T>, BTreeSet<T>, HashSet<T, S>);

impl<T: Items> Items for Option<T> {
    type Item = T::Item;

    fn each<'a>(&'a self, run: impl FnMut(usize, &'a T::Item))
    where
        T::Item: 'a,
    {
        if let Some(items) = self {
            items.each(run);
        }
    }
}

/// Checks the form of a text that has one of these names.
pub fn form<T: Textual>(value: &T, name: &'static str, at: &mut Check) {
    let Some(text) = value.text() else { return };
    let fits = match name {
        "email" => is_email(text),
        "url" => is_url(text),
        "uuid" => is_uuid(text),
        "date" => is_date(text),
        _ => is_date_time(text),
    };
    if !fits {
        at.issue("format", Some(name.into()));
    }
}

pub fn same<T: PartialEq>(value: &T, other: &T, name: &'static str, at: &mut Check) {
    if value != other {
        at.issue("same", Some(name.into()));
    }
}

/// The parts of a name on the internet. With a dot: `ada@gmail` is nearly always a mistake.
fn is_domain(text: &str) -> bool {
    let is_part = |part: &str| {
        let fits = |char: char| char.is_alphanumeric() || char == '-';
        !part.is_empty() && part.len() <= 63 && part.chars().all(fits) && !part.starts_with('-') && !part.ends_with('-')
    };
    let last = text.rsplit('.').next().unwrap_or_default();
    text.contains('.')
        && text.len() <= 253
        && text.split('.').all(is_part)
        && last.chars().count() > 1
        && !last.chars().all(|char| char.is_ascii_digit())
}

/// Of the forms that an address may have, those that people have. Only a message shows that one exists.
fn is_email(text: &str) -> bool {
    let Some((name, domain)) = text.rsplit_once('@') else { return false };
    let fits = |char: char| char.is_alphanumeric() || "!#$%&'*+/=?^_`{|}~-.".contains(char);
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(fits)
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && is_domain(domain)
}

/// An address of the web, whole: `https://example.com/a`.
fn is_url(text: &str) -> bool {
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"));
    let Some(rest) = rest else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (name, port) = match host.rsplit_once(':') {
        // An address of IPv6 has colons of its own.
        Some((name, port)) if !port.contains(']') => (name, Some(port)),
        _ => (host, None),
    };
    let is_six = name.strip_prefix('[').and_then(|name| name.strip_suffix(']'));
    let is_host = name == "localhost"
        || is_domain(name)
        || name.parse::<std::net::Ipv4Addr>().is_ok()
        || is_six.is_some_and(|name| name.parse::<std::net::Ipv6Addr>().is_ok());
    is_host && port.is_none_or(|port| port.parse::<u16>().is_ok()) && !text.contains(|char: char| char.is_whitespace())
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// A number with exactly so many digits.
fn digits(text: &str, count: usize) -> Option<u32> {
    (text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts[..] else { return false };
    let (Some(year), Some(month), Some(day)) = (digits(year, 4), digits(month, 2), digits(day, 2)) else {
        return false;
    };
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u32::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// `2024-02-29T10:00:00Z`, also with parts of a second and with an offset such as `+02:00`.
fn is_date_time(text: &str) -> bool {
    let Some((date, time)) = text.split_once(['T', 't']) else { return false };
    let clock = |text: &str, most: u32| {
        let parts: Option<Vec<u32>> = text.split(':').map(|part| digits(part, 2)).collect();
        parts.is_some_and(|parts| match parts[..] {
            [hour, minute] => most == 59 && hour < 24 && minute < 60,
            // 60 is a second that is put in now and then.
            [hour, minute, second] => most == 60 && hour < 24 && minute < 60 && second <= 60,
            _ => false,
        })
    };
    let (time, has_zone) = match time.strip_suffix(['Z', 'z']) {
        Some(time) => (time, true),
        None => match time.rfind(['+', '-']) {
            Some(place) => (&time[..place], clock(&time[place + 1..], 59)),
            None => return false,
        },
    };
    let (whole, part) = time.split_once('.').map_or((time, None), |(whole, part)| (whole, Some(part)));
    let is_part = part.is_none_or(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    is_date(date) && has_zone && is_part && clock(whole, 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_that_people_have_fit_and_slips_do_not() {
        for good in ["ada@example.com", "a.b+c@sub.example.co.uk", "żółć@przykład.pl", "o'neil@example.ie"] {
            assert!(is_email(good), "{good}");
        }
        for bad in [
            "",
            "ada",
            "ada@",
            "@example.com",
            "ada@gmail",
            "a b@example.com",
            ".a@b.com",
            "a..b@c.com",
            "a@b..com",
            "a@1.2.3.4",
            "a@-b.com",
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn whole_addresses_of_the_web_fit() {
        for good in ["https://example.com", "http://localhost:3000/a?b#c", "https://127.0.0.1", "http://[::1]:80/"] {
            assert!(is_url(good), "{good}");
        }
        for bad in [
            "example.com",
            "ftp://example.com",
            "https://",
            "https://a b.com",
            "https://example.com:99999",
            "https://x",
        ] {
            assert!(!is_url(bad), "{bad}");
        }
    }

    #[test]
    fn only_days_and_times_that_exist_fit() {
        for good in ["2024-02-29", "2000-02-29", "1999-12-31"] {
            assert!(is_date(good), "{good}");
        }
        for bad in
            ["2023-02-29", "1900-02-29", "2024-13-01", "2024-00-10", "2024-04-31", "24-01-01", "2024-1-1", "+024-01-01"]
        {
            assert!(!is_date(bad), "{bad}");
        }
        for good in ["2024-02-29T10:00:00Z", "2024-02-29T23:59:60.123+02:00", "2024-02-29t10:00:00z"] {
            assert!(is_date_time(good), "{good}");
        }
        for bad in [
            "2024-02-29",
            "2024-02-29T10:00:00",
            "2024-02-29T24:00:00Z",
            "2024-02-29T10:00Z",
            "2024-02-29T10:00:00.Z",
            "2024-02-29T10:00:00+2",
        ] {
            assert!(!is_date_time(bad), "{bad}");
        }
        assert!(is_uuid("123e4567-e89b-12d3-a456-426614174000"));
        assert!(!is_uuid("123e4567-e89b-12d3-a456-42661417400g") && !is_uuid("123e4567e89b12d3a456426614174000"));
    }
}
