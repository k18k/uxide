//! Any JSON: reading text into it, and writing it.

use std::borrow::Cow;
use std::fmt;
use std::ops::Index;

use crate::errors::{Errors, Issue};

/// Any JSON, for data whose shape nobody knows before. [`json!`](crate::json!) writes it.
///
/// ```
/// use uxv::Json;
///
/// let json = Json::parse(r#"{ "name": "Ada", "tags": ["a", "b"], "age": 36 }"#)?;
/// assert_eq!(json["name"].as_text(), Some("Ada"));
/// assert!(json["tags"][1] == "b" && json["age"] == 36);
/// // What is not there is `null`, however deep. `get` and `at` tell the two apart.
/// assert!(json["address"]["city"].is_null() && json.get("address").is_none());
/// assert_eq!(json.to_string(), r#"{"name":"Ada","tags":["a","b"],"age":36}"#);
/// # Ok::<(), uxv::Errors>(())
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Json<'a> {
    #[default]
    Null,
    Bool(bool),
    /// As it was written, so that no digit of a large one gets lost.
    Number(Cow<'a, str>),
    Text(Cow<'a, str>),
    List(Vec<Json<'a>>),
    /// In the order in which the keys came.
    Object(Vec<(Cow<'a, str>, Json<'a>)>),
}

impl<'a> Json<'a> {
    /// Reads JSON text. What is wrong with it comes as an issue `syntax` with the line and the column.
    pub fn parse(text: &'a str) -> Result<Self, Errors> {
        let mut parser = Parser { text, at: 0, depth: 0 };
        let whole = parser.value().and_then(|json| {
            parser.space();
            if parser.at == text.len() { Ok(json) } else { Err("nothing more") }
        });
        whole.map_err(|wanted| parser.error(wanted))
    }

    /// The value under this key of an object.
    pub fn get(&self, key: &str) -> Option<&Json<'a>> {
        match self {
            Json::Object(entries) => entries.iter().find(|(own, _)| own == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The value at this place of a list.
    pub fn at(&self, index: usize) -> Option<&Json<'a>> {
        match self {
            Json::List(items) => items.get(index),
            _ => None,
        }
    }

    /// The items of a list, and nothing of anything else.
    pub fn items(&self) -> &[Json<'a>] {
        if let Json::List(items) = self { items } else { &[] }
    }

    /// The keys and values of an object, and nothing of anything else.
    pub fn entries(&self) -> &[(Cow<'a, str>, Json<'a>)] {
        if let Json::Object(entries) = self { entries } else { &[] }
    }

    /// An object without anything in it, for [`with`](Self::with).
    pub fn object() -> Self {
        Json::Object(Vec::new())
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn as_text(&self) -> Option<&str> {
        if let Json::Text(text) = self { Some(text) } else { None }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let Json::Bool(is) = self { Some(*is) } else { None }
    }

    /// A number as any type of number that it fits into.
    pub fn as_number<N: std::str::FromStr>(&self) -> Option<N> {
        if let Json::Number(number) = self { number.parse().ok() } else { None }
    }

    /// The same without the text that it was read from.
    pub fn into_owned(self) -> Json<'static> {
        let own = |text: Cow<'a, str>| Cow::Owned(text.into_owned());
        match self {
            Json::Null => Json::Null,
            Json::Bool(is) => Json::Bool(is),
            Json::Number(number) => Json::Number(own(number)),
            Json::Text(text) => Json::Text(own(text)),
            Json::List(items) => Json::List(items.into_iter().map(Json::into_owned).collect()),
            Json::Object(entries) => {
                Json::Object(entries.into_iter().map(|(key, value)| (own(key), value.into_owned())).collect())
            }
        }
    }

    /// Adds an entry to an object, in place of one with the same key. Anything else stays as it is.
    pub fn with(mut self, key: impl Into<Cow<'a, str>>, value: impl Into<Json<'a>>) -> Self {
        if let Json::Object(entries) = &mut self {
            let (key, value) = (key.into(), value.into());
            match entries.iter_mut().find(|(own, _)| *own == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key, value)),
            }
        }
        self
    }

    pub(crate) fn write_to(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(is) => out.push_str(if *is { "true" } else { "false" }),
            Json::Number(number) => out.push_str(number),
            Json::Text(text) => write_text(text, out),
            Json::List(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            Json::Object(entries) => {
                out.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_text(key, out);
                    out.push(':');
                    value.write_to(out);
                }
                out.push('}');
            }
        }
    }
}

impl fmt::Display for Json<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write_to(&mut out);
        formatter.write_str(&out)
    }
}

static NULL: Json<'static> = Json::Null;

/// `null` if there is no such key.
impl<'a> Index<&str> for Json<'a> {
    type Output = Json<'a>;

    fn index(&self, key: &str) -> &Json<'a> {
        self.get(key).unwrap_or(&NULL)
    }
}

/// `null` if there is no such item.
impl<'a> Index<usize> for Json<'a> {
    type Output = Json<'a>;

    fn index(&self, index: usize) -> &Json<'a> {
        self.at(index).unwrap_or(&NULL)
    }
}

impl PartialEq<str> for Json<'_> {
    fn eq(&self, text: &str) -> bool {
        self.as_text() == Some(text)
    }
}

impl PartialEq<&str> for Json<'_> {
    fn eq(&self, text: &&str) -> bool {
        self.as_text() == Some(text)
    }
}

impl PartialEq<bool> for Json<'_> {
    fn eq(&self, is: &bool) -> bool {
        self.as_bool() == Some(*is)
    }
}

impl<'a, T: Into<Json<'a>>> From<Option<T>> for Json<'a> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Json::Null, Into::into)
    }
}

impl<'a> From<&'a String> for Json<'a> {
    fn from(text: &'a String) -> Self {
        Json::Text(text.as_str().into())
    }
}

impl<'a> From<Cow<'a, str>> for Json<'a> {
    fn from(text: Cow<'a, str>) -> Self {
        Json::Text(text)
    }
}

impl From<()> for Json<'_> {
    fn from((): ()) -> Self {
        Json::Null
    }
}

impl<'a, T: Into<Json<'a>>, const COUNT: usize> From<[T; COUNT]> for Json<'a> {
    fn from(items: [T; COUNT]) -> Self {
        Json::List(items.into_iter().map(Into::into).collect())
    }
}

impl From<bool> for Json<'_> {
    fn from(is: bool) -> Self {
        Json::Bool(is)
    }
}

impl From<&bool> for Json<'_> {
    fn from(is: &bool) -> Self {
        Json::Bool(*is)
    }
}

impl<'a> From<&'a str> for Json<'a> {
    fn from(text: &'a str) -> Self {
        Json::Text(text.into())
    }
}

impl From<String> for Json<'_> {
    fn from(text: String) -> Self {
        Json::Text(text.into())
    }
}

impl<'a, T: Into<Json<'a>>> From<Vec<T>> for Json<'a> {
    fn from(items: Vec<T>) -> Self {
        Json::List(items.into_iter().map(Into::into).collect())
    }
}

macro_rules! from_numbers {
    ($($number:ty),*) => {$(
        impl PartialEq<$number> for Json<'_> {
            fn eq(&self, number: &$number) -> bool {
                self.as_number() == Some(*number)
            }
        }

        impl From<&$number> for Json<'_> {
            fn from(number: &$number) -> Self {
                (*number).into()
            }
        }

        impl From<$number> for Json<'_> {
            fn from(number: $number) -> Self {
                Json::Number(number.to_string().into())
            }
        }
    )*};
}
from_numbers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

macro_rules! from_floats {
    ($($number:ty),*) => {$(
        impl PartialEq<$number> for Json<'_> {
            fn eq(&self, number: &$number) -> bool {
                self.as_number() == Some(*number)
            }
        }

        impl From<&$number> for Json<'_> {
            fn from(number: &$number) -> Self {
                (*number).into()
            }
        }

        /// JSON has no infinity and nothing that is not a number: these become `null`.
        impl From<$number> for Json<'_> {
            fn from(number: $number) -> Self {
                if number.is_finite() { Json::Number(format!("{number:?}").into()) } else { Json::Null }
            }
        }
    )*};
}
from_floats!(f32, f64);

/// Writes [`Json`] as it looks, with values of the program in it:
///
/// ```
/// use uxv::json;
///
/// let (name, tags) = ("Ada", vec!["a", "b"]);
/// let json = json!({ "name": name, "tags": tags, "address": { "city": null }, "sizes": [1, 2.5, -3], "is_new": true });
/// assert_eq!(
///     json.to_string(),
///     r#"{"name":"Ada","tags":["a","b"],"address":{"city":null},"sizes":[1,2.5,-3],"is_new":true}"#
/// );
/// ```
///
/// A value is anything with `#[derive(Uxv)]`, a text, a number, and lists and `Option`s of them. It is only looked at,
/// so the program can go on using it. A key is a text or `(an expression)`.
#[macro_export]
macro_rules! json {
    (null) => { $crate::Json::Null };
    ([ $($items:tt)* ]) => { $crate::Json::List($crate::__json!(@list [] $($items)*)) };
    ({ $($entries:tt)* }) => {{
        #[allow(unused_mut)]
        let mut entries = ::std::vec::Vec::new();
        $crate::__json!(@object entries $($entries)*);
        $crate::Json::Object(entries)
    }};
    ($value:expr) => {{
        #[allow(unused_imports)]
        use $crate::made::{GivenData as _, GivenInto as _, GivenRef as _, GivenRefRef as _};
        #[allow(clippy::needless_borrow)]
        (&$crate::made::Given(&$value)).json()
    }};
}

/// Takes one value after the other. What looks like JSON goes back to `json!`, and the rest is an expression.
#[doc(hidden)]
#[macro_export]
macro_rules! __json {
    (@list [$($done:expr,)*]) => { ::std::vec![$($done),*] };
    (@list [$($done:expr,)*] null $(, $($rest:tt)*)?) => {
        $crate::__json!(@list [$($done,)* $crate::json!(null),] $($($rest)*)?)
    };
    (@list [$($done:expr,)*] [$($inside:tt)*] $(, $($rest:tt)*)?) => {
        $crate::__json!(@list [$($done,)* $crate::json!([$($inside)*]),] $($($rest)*)?)
    };
    (@list [$($done:expr,)*] {$($inside:tt)*} $(, $($rest:tt)*)?) => {
        $crate::__json!(@list [$($done,)* $crate::json!({$($inside)*}),] $($($rest)*)?)
    };
    (@list [$($done:expr,)*] $value:expr $(, $($rest:tt)*)?) => {
        $crate::__json!(@list [$($done,)* $crate::json!($value),] $($($rest)*)?)
    };
    (@object $entries:ident) => {};
    (@object $entries:ident $key:tt : null $(, $($rest:tt)*)?) => {
        $entries.push(($key.into(), $crate::json!(null)));
        $crate::__json!(@object $entries $($($rest)*)?);
    };
    (@object $entries:ident $key:tt : [$($inside:tt)*] $(, $($rest:tt)*)?) => {
        $entries.push(($key.into(), $crate::json!([$($inside)*])));
        $crate::__json!(@object $entries $($($rest)*)?);
    };
    (@object $entries:ident $key:tt : {$($inside:tt)*} $(, $($rest:tt)*)?) => {
        $entries.push(($key.into(), $crate::json!({$($inside)*})));
        $crate::__json!(@object $entries $($($rest)*)?);
    };
    (@object $entries:ident $key:tt : $value:expr $(, $($rest:tt)*)?) => {
        $entries.push(($key.into(), $crate::json!($value)));
        $crate::__json!(@object $entries $($($rest)*)?);
    };
}

impl<'a> From<&&'a str> for Json<'a> {
    fn from(text: &&'a str) -> Self {
        Json::Text((*text).into())
    }
}

impl<'a, T: Clone + Into<Json<'a>>> From<&[T]> for Json<'a> {
    fn from(items: &[T]) -> Self {
        Json::List(items.iter().cloned().map(Into::into).collect())
    }
}

/// What can be written as JSON: everything with an [`Uxv`](crate::Uxv), and texts that belong to somebody else, which
/// nobody could read back.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be written as JSON",
    note = "a type of yours takes `#[derive(Uxv)]`. `uxv::json!({{ \"name\": name }})` writes any other JSON"
)]
pub trait ToJson {
    fn append_to(&self, out: &mut String);
}

impl<T: crate::Uxv> ToJson for T {
    fn append_to(&self, out: &mut String) {
        self.write(out);
    }
}

macro_rules! borrowed {
    ($([$($generics:tt)*] $kind:ty),*) => {$(
        impl<$($generics)*> ToJson for $kind {
            fn append_to(&self, out: &mut String) {
                Json::from(self.clone()).write_to(out);
            }
        }
    )*};
}
borrowed!([] &str, [] Option<&str>, [] Vec<&str>, [] &[&str], [const COUNT: usize] [&str; COUNT]);

/// What a program can keep while somebody develops it: also texts of the code, which nobody owns. Reading one of them
/// keeps its few bytes for ever, so this is for nothing else.
pub trait Saved: Sized {
    fn save(&self) -> Json<'static>;
    fn saved(json: Json<'static>) -> Option<Self>;
}

impl<T: crate::Uxv> Saved for T {
    fn save(&self) -> Json<'static> {
        self.to_value()
    }

    fn saved(json: Json<'static>) -> Option<Self> {
        T::read(json, &mut Default::default())
    }
}

fn forever(json: &Json<'_>) -> Option<&'static str> {
    json.as_text().map(|text| &*Box::leak(Box::from(text)))
}

macro_rules! saved_texts {
    ($($kind:ty, |$json:ident| $read:expr;)*) => {$(
        impl Saved for $kind {
            fn save(&self) -> Json<'static> {
                Json::from(self.clone())
            }

            fn saved($json: Json<'static>) -> Option<Self> {
                $read
            }
        }
    )*};
}
saved_texts! {
    &'static str, |json| forever(&json);
    Option<&'static str>, |json| Some(forever(&json));
    Vec<&'static str>, |json| json.items().iter().map(forever).collect();
}

/// A value in `json!`, which takes the first of these ways that fits.
pub struct Given<'a, T: ?Sized>(pub &'a T);

fn appended(value: &impl ToJson) -> Json<'static> {
    let mut out = String::new();
    value.append_to(&mut out);
    Json::parse(&out).map(Json::into_owned).unwrap_or_default()
}

pub trait GivenData {
    fn json(&self) -> Json<'static>;
}

impl<T: ToJson> GivenData for Given<'_, T> {
    fn json(&self) -> Json<'static> {
        appended(self.0)
    }
}

pub trait GivenRef {
    fn json(&self) -> Json<'static>;
}

impl<T: crate::Uxv> GivenRef for Given<'_, &T> {
    fn json(&self) -> Json<'static> {
        appended(*self.0)
    }
}

pub trait GivenRefRef {
    fn json(&self) -> Json<'static>;
}

impl<T: crate::Uxv> GivenRefRef for Given<'_, &&T> {
    fn json(&self) -> Json<'static> {
        appended(**self.0)
    }
}

pub trait GivenInto {
    fn json(&self) -> Json<'static>;
}

impl<'a, T: Clone + Into<Json<'a>>> GivenInto for &Given<'_, T> {
    fn json(&self) -> Json<'static> {
        self.0.clone().into().into_owned()
    }
}

/// Writes a text in quotes.
pub fn write_text(text: &str, out: &mut String) {
    out.push('"');
    let mut done = 0;
    for (at, byte) in text.bytes().enumerate() {
        let short = match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..0x20 => "",
            _ => continue,
        };
        out.push_str(&text[done..at]);
        out.push_str(short);
        if short.is_empty() {
            let digit = |value: u8| char::from(b"0123456789abcdef"[usize::from(value)]);
            out.push_str("\\u00");
            out.push(digit(byte >> 4));
            out.push(digit(byte & 15));
        }
        done = at + 1;
    }
    out.push_str(&text[done..]);
    out.push('"');
}

/// How deep lists and objects may lie in each other: what somebody sends must not use up the stack.
const DEEPEST: usize = 128;

struct Parser<'a> {
    text: &'a str,
    /// Always where a character begins.
    at: usize,
    depth: usize,
}

/// What should have been there.
type Wanted = &'static str;

impl<'a> Parser<'a> {
    fn error(&self, wanted: Wanted) -> Errors {
        let before = &self.text[..self.at.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let column = before.chars().rev().take_while(|char| *char != '\n').count() + 1;
        Issue::new("syntax", Some(format!("{wanted} at line {line}, column {column}").into())).into()
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    fn take(&mut self, byte: u8) -> bool {
        let is_there = self.peek() == Some(byte);
        self.at += usize::from(is_there);
        is_there
    }

    fn word(&mut self, word: &str, json: Json<'a>) -> Result<Json<'a>, Wanted> {
        if !self.text[self.at..].starts_with(word) {
            return Err("a value");
        }
        self.at += word.len();
        Ok(json)
    }

    fn value(&mut self) -> Result<Json<'a>, Wanted> {
        self.space();
        match self.peek() {
            Some(b'"') => self.string().map(Json::Text),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'{') => self.inside(Self::object),
            Some(b'[') => self.inside(Self::list),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            _ => Err("a value"),
        }
    }

    fn inside(&mut self, read: impl FnOnce(&mut Self) -> Result<Json<'a>, Wanted>) -> Result<Json<'a>, Wanted> {
        if self.depth == DEEPEST {
            return Err("fewer levels");
        }
        self.at += 1;
        self.depth += 1;
        let json = read(self)?;
        self.depth -= 1;
        Ok(json)
    }

    fn list(&mut self) -> Result<Json<'a>, Wanted> {
        let mut items = Vec::new();
        self.space();
        if self.take(b']') {
            return Ok(Json::List(items));
        }
        loop {
            items.push(self.value()?);
            self.space();
            if self.take(b']') {
                return Ok(Json::List(items));
            }
            if !self.take(b',') {
                return Err("`,` or `]`");
            }
        }
    }

    fn object(&mut self) -> Result<Json<'a>, Wanted> {
        let mut entries = Vec::new();
        self.space();
        if self.take(b'}') {
            return Ok(Json::Object(entries));
        }
        loop {
            self.space();
            if self.peek() != Some(b'"') {
                return Err("a key in quotes");
            }
            let key = self.string()?;
            self.space();
            if !self.take(b':') {
                return Err("`:`");
            }
            entries.push((key, self.value()?));
            self.space();
            if self.take(b'}') {
                return Ok(Json::Object(entries));
            }
            if !self.take(b',') {
                return Err("`,` or `}`");
            }
        }
    }

    fn digits(&mut self) -> Result<(), Wanted> {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        if self.at > start { Ok(()) } else { Err("a digit") }
    }

    fn number(&mut self) -> Result<Json<'a>, Wanted> {
        let start = self.at;
        self.take(b'-');
        if !self.take(b'0') {
            self.digits()?;
        }
        if self.take(b'.') {
            self.digits()?;
        }
        if self.take(b'e') || self.take(b'E') {
            let _ = self.take(b'+') || self.take(b'-');
            self.digits()?;
        }
        Ok(Json::Number(self.text[start..self.at].into()))
    }

    /// Most texts have no backslash and are not copied.
    fn string(&mut self) -> Result<Cow<'a, str>, Wanted> {
        self.at += 1;
        let mut own = String::new();
        loop {
            let start = self.at;
            let rest = &self.text.as_bytes()[start..];
            let Some(length) = rest.iter().position(|byte| matches!(byte, b'"' | b'\\' | 0..0x20)) else {
                self.at = self.text.len();
                return Err("the end of a text");
            };
            self.at += length;
            let part = &self.text[start..self.at];
            match rest[length] {
                b'"' => {
                    self.at += 1;
                    if own.is_empty() {
                        return Ok(part.into());
                    }
                    own.push_str(part);
                    return Ok(own.into());
                }
                b'\\' => {
                    own.push_str(part);
                    self.at += 1;
                    own.push(self.escaped()?);
                }
                _ => return Err("no line break or other control character in a text"),
            }
        }
    }

    fn escaped(&mut self) -> Result<char, Wanted> {
        let char = match self.peek() {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.at += 1;
                return self.unicode();
            }
            _ => return Err("one of \" \\ / b f n r t u"),
        };
        self.at += 1;
        Ok(char)
    }

    fn four(&mut self) -> Result<u32, Wanted> {
        let digits = self.text.as_bytes().get(self.at..self.at + 4).unwrap_or_default();
        if digits.len() != 4 || !digits.iter().all(u8::is_ascii_hexdigit) {
            return Err("four hexadecimal digits");
        }
        self.at += 4;
        let value = |digit: u8| char::from(digit).to_digit(16).unwrap_or_default();
        Ok(digits.iter().fold(0, |sum, digit| sum * 16 + value(*digit)))
    }

    /// A character, or the first half of one from beyond the first 65,536.
    fn unicode(&mut self) -> Result<char, Wanted> {
        let first = self.four()?;
        let code = if (0xd800..0xdc00).contains(&first) {
            if !(self.take(b'\\') && self.take(b'u')) {
                return Err("the second half of a character");
            }
            let second = self.four()?;
            if !(0xdc00..0xe000).contains(&second) {
                return Err("the second half of a character");
            }
            0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)
        } else {
            first
        };
        char::from_u32(code).ok_or("a whole character")
    }
}
