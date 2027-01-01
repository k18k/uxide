//! What the code of `#[derive(Uxv)]` calls. Here and not there, so that it is in a program only once.

use std::borrow::Cow;

use crate::errors::{Check, Issue};
use crate::json::write_text;
use crate::schema::Shape;
use crate::{Json, Schemas, Uxv};

/// The entries of an object that nobody has taken yet.
pub struct Object<'a> {
    entries: Vec<(Cow<'a, str>, Option<Json<'a>>)>,
    /// Where the next field probably is: most objects have theirs in the order of the struct.
    next: usize,
}

impl<'a> Object<'a> {
    pub fn open(json: Json<'a>, at: &mut Check) -> Option<Self> {
        let Json::Object(entries) = json else {
            at.issue("type", Some("object".into()));
            return None;
        };
        Some(Object { entries: entries.into_iter().map(|(key, value)| (key, Some(value))).collect(), next: 0 })
    }

    fn take(&mut self, names: &[&str]) -> Option<Json<'a>> {
        let fits = |(key, value): &(Cow<'a, str>, Option<Json<'a>>)| value.is_some() && names.contains(&&**key);
        let place = match self.entries.get(self.next) {
            Some(entry) if fits(entry) => self.next,
            _ => self.entries.iter().position(fits)?,
        };
        self.next = place + 1;
        self.entries[place].1.take()
    }

    /// Reads a field. The first of its names is the one that it is written with.
    pub fn field<T>(
        &mut self,
        names: &[&'static str],
        at: &mut Check,
        missing: impl FnOnce() -> Option<T>,
        read: impl FnOnce(Json<'a>, &mut Check) -> Option<T>,
    ) -> Option<T> {
        match self.take(names) {
            Some(json) => at.key(names[0], |at| read(json, at)),
            None => {
                let value = missing();
                if value.is_none() {
                    at.key(names[0], |at| at.issue("required", None));
                }
                value
            }
        }
    }

    /// What no field has taken, for a map that gets the rest.
    pub fn rest(&mut self) -> Vec<(Cow<'a, str>, Json<'a>)> {
        self.entries.iter_mut().filter_map(|(key, value)| Some((key.clone(), value.take()?))).collect()
    }

    /// Reports the keys that are left.
    pub fn close(self, at: &mut Check) {
        let (taken, left): (Vec<_>, Vec<_>) = self.entries.into_iter().partition(|(_, value)| value.is_none());
        for (key, _) in left {
            let is_known = taken.iter().any(|(own, _)| *own == key);
            if is_known {
                at.issue("uniqueKeys", Some(key.into_owned().into()));
            } else {
                at.key(key.into_owned(), |at| at.issue("additionalProperties", None));
            }
        }
    }
}

/// Writes the entries of an object.
pub struct Entries<'a> {
    out: &'a mut String,
    is_first: bool,
}

impl<'a> Entries<'a> {
    pub fn write(out: &'a mut String, run: impl FnOnce(&mut Entries<'_>)) {
        out.push('{');
        run(&mut Entries { out, is_first: true });
        out.push('}');
    }

    pub fn entry(&mut self, name: &str, write: impl FnOnce(&mut String)) {
        if !std::mem::take(&mut self.is_first) {
            self.out.push(',');
        }
        write_text(name, self.out);
        self.out.push(':');
        write(self.out);
    }

    /// A field. One that is missing is left out.
    pub fn field<T: Uxv>(&mut self, name: &str, value: &T) {
        if !value.is_missing() {
            self.entry(name, |out| value.write(out));
        }
    }
}

/// Something whose entries can stand among those of another object, for `#[uxv(flatten)]`.
pub trait Fields: Uxv {
    fn read_fields(object: &mut Object<'_>, at: &mut Check) -> Option<Self>;
    fn write_fields(&self, entries: &mut Entries<'_>);
    fn shape(shape: &mut Shape, schemas: &mut Schemas);
}

/// Writes a list out of parts.
pub fn write_list(out: &mut String, parts: &[&dyn Fn(&mut String)]) {
    out.push('[');
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        part(out);
    }
    out.push(']');
}

/// The items of a list with exactly this many.
pub fn exactly<'a, const COUNT: usize>(json: Json<'a>, at: &mut Check) -> Option<[Json<'a>; COUNT]> {
    let Json::List(items) = json else {
        at.issue("type", Some("array".into()));
        return None;
    };
    let count = items.len();
    items.try_into().ok().or_else(|| {
        at.issue(if count < COUNT { "minItems" } else { "maxItems" }, Some(COUNT.to_string().into()));
        None
    })
}

/// The name of a variant and what it holds: `"Name"`, or `{ "Name": … }`.
pub fn variant<'a>(json: Json<'a>, at: &mut Check) -> Option<(Cow<'a, str>, Option<Json<'a>>)> {
    match json {
        Json::Text(name) => Some((name, None)),
        Json::Object(mut entries) if entries.len() == 1 => entries.pop().map(|(name, value)| (name, Some(value))),
        _ => {
            at.issue("type", Some("a variant".into()));
            None
        }
    }
}

/// The same for `#[uxv(tag = "…")]`: the name stands among the fields.
pub fn tagged<'a>(json: Json<'a>, tag: &'static str, at: &mut Check) -> Option<(Cow<'a, str>, Object<'a>)> {
    let mut object = Object::open(json, at)?;
    let name = object.field(
        &[tag],
        at,
        || None,
        |json, at| match json {
            Json::Text(name) => Some(name),
            _ => {
                at.issue("type", Some("string".into()));
                None
            }
        },
    )?;
    Some((name, object))
}

pub fn no_such_variant(at: &mut Check, tag: Option<&'static str>, names: &[&str]) {
    let names = Some(names.join(", ").into());
    match tag {
        Some(tag) => at.key(tag, |at| at.issue("enum", names)),
        None => at.issue("enum", names),
    }
}

/// A unit variant came with a value, or another one without.
pub fn wrong_content(at: &mut Check, name: &'static str, has_content: bool) {
    if has_content {
        at.key(name, |at| at.issue("type", Some("null".into())));
    } else {
        at.key(name, |at| at.issue("required", None));
    }
}

/// How one variant reads itself.
pub type Reader<T> = fn(Json<'_>, &mut Check) -> Option<T>;

/// For `#[uxv(untagged)]`: the first variant that fits. If there is none, the issues of the closest one: of those
/// that have the right kind of value, the one with the fewest.
pub fn first_that_fits<T>(json: Json<'_>, at: &mut Check, variants: &[Reader<T>]) -> Option<T> {
    let mut closest: Option<(bool, Vec<Issue>)> = None;
    for read in variants {
        let (value, issues) = at.aside(|at| {
            let here = at.depth();
            (read(json.clone(), at), here)
        });
        let (value, here) = value;
        if issues.is_empty() && value.is_some() {
            return value;
        }
        let is_other = issues.iter().any(|issue| issue.path.len() == here && issue.code == "type");
        let better = closest.as_ref().is_none_or(|(other, best)| (is_other, issues.len()) < (*other, best.len()));
        if better {
            closest = Some((is_other, issues));
        }
    }
    at.issue("anyOf", None);
    // When all want something else entirely, the list of them says nothing.
    if let Some((false, issues)) = closest {
        at.add(issues);
    }
    None
}
