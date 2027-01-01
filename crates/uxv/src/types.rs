//! How the types of Rust are read and written.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::{Display, Write};
use std::hash::{BuildHasher, Hash};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use crate::errors::Check;
use crate::json::write_text;
use crate::object::{Entries, Fields, Object};
use crate::schema::Shape;
use crate::{Json, Schemas, Uxv, of_type};

fn other<T>(at: &mut Check, wanted: &'static str) -> Option<T> {
    at.issue("type", Some(wanted.into()));
    None
}

impl Uxv for Json<'_> {
    fn read(json: Json<'_>, _at: &mut Check) -> Option<Self> {
        Some(json.into_owned())
    }

    fn write(&self, out: &mut String) {
        self.write_to(out);
    }

    fn schema(_schemas: &mut Schemas) -> Json<'static> {
        Json::Object(Vec::new())
    }

    fn null() -> Option<Self> {
        Some(Json::Null)
    }
}

impl Uxv for bool {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        json.as_bool().or_else(|| other(at, "boolean"))
    }

    fn write(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }

    fn schema(_schemas: &mut Schemas) -> Json<'static> {
        of_type("boolean")
    }
}

/// Reads a whole number, and says how large it may be if it does not fit.
fn whole<N: FromStr>(json: Json<'_>, at: &mut Check, least: impl Display, most: impl Display) -> Option<N> {
    let Json::Number(number) = json else { return other(at, "integer") };
    if let Ok(whole) = number.parse() {
        return Some(whole);
    }
    if number.contains(['.', 'e', 'E']) {
        return other(at, "integer");
    }
    match number.starts_with('-') {
        true => at.issue("minimum", Some(least.to_string().into())),
        false => at.issue("maximum", Some(most.to_string().into())),
    }
    None
}

macro_rules! whole_numbers {
    ($($number:ident),*) => {$(
        impl Uxv for $number {
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                whole(json, at, $number::MIN, $number::MAX)
            }

            fn write(&self, out: &mut String) {
                let _ = write!(out, "{self}");
            }

            fn schema(_schemas: &mut Schemas) -> Json<'static> {
                let schema = of_type("integer");
                // The size of these two is another one in a browser.
                match stringify!($number) {
                    "usize" => schema.with("minimum", 0),
                    "isize" => schema,
                    _ => schema.with("minimum", $number::MIN).with("maximum", $number::MAX),
                }
            }
        }

        impl Key for $number {
            fn read_key(key: Cow<'_, str>) -> Option<Self> {
                key.parse().ok()
            }

            fn write_key(&self) -> Cow<'_, str> {
                self.to_string().into()
            }
        }
    )*};
}
whole_numbers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

// Clippy does not see the `const` where a system has no thread locals of its own.
#[allow(clippy::missing_const_for_thread_local)]
thread_local! {
    static EXACT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn is_exact() -> bool {
    EXACT.get()
}

/// Lets numbers with a point be texts where JSON has no number for them, such as infinity: between two parts of one
/// program, where nobody else reads it.
pub fn exact<T>(run: impl FnOnce() -> T) -> T {
    struct Before(bool);
    impl Drop for Before {
        fn drop(&mut self) {
            EXACT.set(self.0);
        }
    }
    let _before = Before(EXACT.replace(true));
    run()
}

macro_rules! numbers {
    ($($number:ident),*) => {$(
        impl Uxv for $number {
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                let number = match json {
                    Json::Number(number) => number,
                    Json::Text(text) if is_exact() => return text.parse().ok().or_else(|| other(at, "number")),
                    _ => return other(at, "number"),
                };
                match number.parse::<$number>() {
                    Ok(number) if number.is_finite() => Some(number),
                    _ => {
                        let (code, limit) = match number.starts_with('-') {
                            true => ("minimum", $number::MIN),
                            false => ("maximum", $number::MAX),
                        };
                        at.issue(code, Some(format!("{limit:?}").into()));
                        None
                    }
                }
            }

            /// JSON has no infinity and nothing that is not a number: they become `null`.
            fn write(&self, out: &mut String) {
                if self.is_finite() {
                    let _ = write!(out, "{self:?}");
                } else if is_exact() {
                    let _ = write!(out, "\"{self}\"");
                } else {
                    out.push_str("null");
                }
            }

            fn schema(_schemas: &mut Schemas) -> Json<'static> {
                of_type("number")
            }
        }
    )*};
}
numbers!(f32, f64);

impl Uxv for String {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        if let Json::Text(text) = json { Some(text.into_owned()) } else { other(at, "string") }
    }

    fn write(&self, out: &mut String) {
        write_text(self, out);
    }

    fn schema(_schemas: &mut Schemas) -> Json<'static> {
        of_type("string")
    }
}

impl Uxv for Cow<'_, str> {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        String::read(json, at).map(Cow::Owned)
    }

    fn write(&self, out: &mut String) {
        write_text(self, out);
    }

    fn schema(schemas: &mut Schemas) -> Json<'static> {
        String::schema(schemas)
    }
}

impl Uxv for char {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        let Json::Text(text) = json else { return other(at, "string") };
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(char), None) => Some(char),
            (None, _) => {
                at.issue("minLength", Some("1".into()));
                None
            }
            _ => {
                at.issue("maxLength", Some("1".into()));
                None
            }
        }
    }

    fn write(&self, out: &mut String) {
        write_text(self.encode_utf8(&mut [0; 4]), out);
    }

    fn schema(_schemas: &mut Schemas) -> Json<'static> {
        of_type("string").with("minLength", 1).with("maxLength", 1)
    }
}

impl Uxv for () {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        if json == Json::Null { Some(()) } else { other(at, "null") }
    }

    fn write(&self, out: &mut String) {
        out.push_str("null");
    }

    fn schema(_schemas: &mut Schemas) -> Json<'static> {
        of_type("null")
    }

    fn null() -> Option<Self> {
        Some(())
    }
}

/// A missing field and `null` are both `None`, and `None` is left out when it is written. To tell them apart, as in a
/// change of a few fields, use `Option<Option<T>>`: missing is `None`, and `null` is `Some(None)`.
impl<T: Uxv> Uxv for Option<T> {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        if json == Json::Null { Some(T::null()) } else { T::read(json, at).map(Some) }
    }

    fn write(&self, out: &mut String) {
        match self {
            Some(value) => value.write(out),
            None => out.push_str("null"),
        }
    }

    fn schema(schemas: &mut Schemas) -> Json<'static> {
        let inner = T::schema(schemas);
        if T::null().is_some() {
            return inner;
        }
        Json::Object(Vec::new()).with("anyOf", vec![inner, of_type("null")])
    }

    fn check_in(&self, at: &mut Check) {
        if let Some(value) = self {
            value.check_in(at);
        }
    }

    fn null() -> Option<Self> {
        Some(T::null())
    }

    fn missing() -> Option<Self> {
        Some(None)
    }

    fn is_missing(&self) -> bool {
        self.is_none()
    }
}

macro_rules! boxes {
    ($($place:ident),*) => {$(
        impl<T: Uxv> Uxv for $place<T> {
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                T::read(json, at).map($place::new)
            }

            fn write(&self, out: &mut String) {
                (**self).write(out);
            }

            fn schema(schemas: &mut Schemas) -> Json<'static> {
                T::schema(schemas)
            }

            fn check_in(&self, at: &mut Check) {
                (**self).check_in(at);
            }

            fn null() -> Option<Self> {
                T::null().map($place::new)
            }

            fn missing() -> Option<Self> {
                T::missing().map($place::new)
            }

            fn is_missing(&self) -> bool {
                (**self).is_missing()
            }
        }
    )*};
}
boxes!(Box, Rc, Arc);

/// Reads all items, also after one that is wrong, to find everything.
fn items<T: Uxv>(json: Json<'_>, at: &mut Check) -> Option<Vec<T>> {
    let Json::List(items) = json else { return other(at, "array") };
    let count = items.len();
    let mut all = Vec::with_capacity(count);
    for (index, item) in items.into_iter().enumerate() {
        all.extend(at.item(index, |at| T::read(item, at)));
    }
    (all.len() == count).then_some(all)
}

fn write_items<'a, T: Uxv + 'a>(items: impl IntoIterator<Item = &'a T>, out: &mut String) {
    out.push('[');
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        item.write(out);
    }
    out.push(']');
}

fn check_items<'a, T: Uxv + 'a>(items: impl IntoIterator<Item = &'a T>, at: &mut Check) {
    for (index, item) in items.into_iter().enumerate() {
        at.item(index, |at| item.check_in(at));
    }
}

macro_rules! lists {
    ($($list:ident<T $(: $bound:ident $(+ $more:ident)*)? $(, $state:ident)?>;)*) => {$(
        impl<T: Uxv $(+ $bound $(+ $more)*)? $(, $state: BuildHasher + Default)?> Uxv for $list<T $(, $state)?> {
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                items(json, at).map(|items: Vec<T>| items.into_iter().collect())
            }

            fn write(&self, out: &mut String) {
                write_items(self, out);
            }

            fn schema(schemas: &mut Schemas) -> Json<'static> {
                of_type("array").with("items", T::schema(schemas))
            }

            fn check_in(&self, at: &mut Check) {
                check_items(self, at);
            }
        }
    )*};
}
lists! {
    Vec<T>;
    VecDeque<T>;
    BTreeSet<T: Ord>;
    HashSet<T: Eq + Hash, S>;
}

impl<T: Uxv, const COUNT: usize> Uxv for [T; COUNT] {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        let json = Json::List(Vec::from(crate::object::exactly::<COUNT>(json, at)?));
        items(json, at)?.try_into().ok()
    }

    fn write(&self, out: &mut String) {
        write_items(self, out);
    }

    fn schema(schemas: &mut Schemas) -> Json<'static> {
        of_type("array").with("items", T::schema(schemas)).with("minItems", COUNT).with("maxItems", COUNT)
    }

    fn check_in(&self, at: &mut Check) {
        check_items(self, at);
    }
}

macro_rules! tuples {
    ($($count:literal: $($place:tt $name:ident),+;)*) => {$(
        impl<$($name: Uxv),+> Uxv for ($($name,)+) {
            #[allow(non_snake_case)]
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                let [$($name),+] = crate::object::exactly::<$count>(json, at)?;
                let all = ($(at.item($place, |at| $name::read($name, at)),)+);
                Some(($(all.$place?,)+))
            }

            fn write(&self, out: &mut String) {
                crate::object::write_list(out, &[$(&|out| self.$place.write(out)),+]);
            }

            fn schema(schemas: &mut Schemas) -> Json<'static> {
                let all: Vec<Json> = vec![$($name::schema(schemas)),+];
                of_type("array").with("prefixItems", all).with("items", false).with("minItems", $count)
            }

            fn check_in(&self, at: &mut Check) {
                $(at.item($place, |at| self.$place.check_in(at));)+
            }
        }
    )*};
}
tuples! {
    1: 0 A;
    2: 0 A, 1 B;
    3: 0 A, 1 B, 2 C;
    4: 0 A, 1 B, 2 C, 3 D;
    5: 0 A, 1 B, 2 C, 3 D, 4 E;
    6: 0 A, 1 B, 2 C, 3 D, 4 E, 5 F;
    7: 0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G;
    8: 0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H;
}

/// What can be the key of a map. In JSON every key is a text.
pub trait Key: Sized {
    fn read_key(key: Cow<'_, str>) -> Option<Self>;
    fn write_key(&self) -> Cow<'_, str>;
}

impl Key for String {
    fn read_key(key: Cow<'_, str>) -> Option<Self> {
        Some(key.into_owned())
    }

    fn write_key(&self) -> Cow<'_, str> {
        self.as_str().into()
    }
}

impl Key for Cow<'static, str> {
    fn read_key(key: Cow<'_, str>) -> Option<Self> {
        Some(key.into_owned().into())
    }

    fn write_key(&self) -> Cow<'_, str> {
        (**self).into()
    }
}

fn read_entries<K: Key, V: Uxv>(entries: Vec<(Cow<'_, str>, Json<'_>)>, at: &mut Check) -> Option<Vec<(K, V)>> {
    let count = entries.len();
    let read = |(key, value): (Cow<'_, str>, Json<'_>)| {
        at.key(key.clone().into_owned(), |at| {
            let value = V::read(value, at);
            let key = K::read_key(key).or_else(|| other(at, "another key"));
            Some((key?, value?))
        })
    };
    let all: Vec<_> = entries.into_iter().filter_map(read).collect();
    (all.len() == count).then_some(all)
}

macro_rules! maps {
    ($($map:ident<K: $bound:ident $(+ $more:ident)*, V $(, $state:ident)?>;)*) => {$(
        impl<K: Key + $bound $(+ $more)*, V: Uxv $(, $state: BuildHasher + Default)?> Uxv for $map<K, V $(, $state)?> {
            fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
                let Json::Object(entries) = json else { return other(at, "object") };
                let count = entries.len();
                let map: Self = read_entries(entries, at)?.into_iter().collect();
                if map.len() < count {
                    at.issue("uniqueKeys", None);
                }
                Some(map)
            }

            fn write(&self, out: &mut String) {
                Entries::write(out, |entries| self.write_fields(entries));
            }

            fn schema(schemas: &mut Schemas) -> Json<'static> {
                of_type("object").with("additionalProperties", V::schema(schemas))
            }

            fn check_in(&self, at: &mut Check) {
                for (key, value) in self {
                    at.key(key.write_key().into_owned(), |at| value.check_in(at));
                }
            }
        }

        impl<K: Key + $bound $(+ $more)*, V: Uxv $(, $state: BuildHasher + Default)?> Fields for $map<K, V $(, $state)?> {
            fn read_fields(object: &mut Object<'_>, at: &mut Check) -> Option<Self> {
                Some(read_entries(object.rest(), at)?.into_iter().collect())
            }

            fn write_fields(&self, entries: &mut Entries<'_>) {
                for (key, value) in self {
                    entries.entry(&key.write_key(), |out| value.write(out));
                }
            }

            fn shape(shape: &mut Shape, schemas: &mut Schemas) {
                shape.others(V::schema(schemas));
            }
        }
    )*};
}
maps! {
    BTreeMap<K: Ord, V>;
    HashMap<K: Eq + Hash, V, S>;
}

/// For `#[uxv(text)]`: a type that is a text in JSON, by its `Display` and `FromStr`.
pub fn read_text<T: FromStr>(json: Json<'_>, at: &mut Check) -> Option<T> {
    let Json::Text(text) = json else { return other(at, "string") };
    text.parse().ok().or_else(|| other(at, short_name::<T>()))
}

pub fn write_as_text(value: &impl Display, out: &mut String) {
    write_text(&value.to_string(), out);
}

/// The name of a type without the modules around it.
pub(crate) fn short_name<T: ?Sized>() -> &'static str {
    let name = std::any::type_name::<T>();
    let end = name.find('<').unwrap_or(name.len());
    &name[name[..end].rfind("::").map_or(0, |at| at + 2)..]
}
