//! What the data looks like, as JSON Schema.

use crate::types::short_name;
use crate::{Json, Uxv};

/// The schemas of the structs and enums that a schema names. Each is there once, also if it contains itself.
#[derive(Default)]
pub struct Schemas {
    all: Vec<Named>,
}

struct Named {
    /// With its modules, since two types may have the same short name.
    whole: &'static str,
    name: String,
    schema: Json<'static>,
    uses: usize,
}

impl Schemas {
    /// A reference to the schema of this type, which `make` makes the first time.
    pub fn named<T>(&mut self, make: impl FnOnce(&mut Self) -> Json<'static>) -> Json<'static> {
        let whole = std::any::type_name::<T>();
        let place = match self.all.iter().position(|one| one.whole == whole) {
            Some(place) => place,
            None => {
                let short: String = short_name::<T>().chars().filter(|char| char.is_alphanumeric()).collect();
                let others = self.all.iter().filter(|one| one.name.trim_end_matches(char::is_numeric) == short).count();
                let name = if others == 0 { short } else { format!("{short}{}", others + 1) };
                let place = self.all.len();
                self.all.push(Named { whole, name, schema: Json::Null, uses: 0 });
                let schema = make(self);
                self.all[place].schema = schema;
                place
            }
        };
        self.all[place].uses += 1;
        Json::Object(vec![("$ref".into(), format!("#/$defs/{}", self.all[place].name).into())])
    }

    pub(crate) fn whole<T: Uxv>() -> Json<'static> {
        let mut schemas = Self::default();
        let mut root = T::schema(&mut schemas);
        // The first is the type itself. If nothing else names it, it stands there and not behind a reference.
        let is_named = matches!(&root, Json::Object(entries) if entries.len() == 1 && entries[0].0 == "$ref");
        if is_named && schemas.all[0].uses == 1 {
            root = schemas.all.remove(0).schema;
        }
        let dialect = Json::from("https://json-schema.org/draft/2020-12/schema");
        let Json::Object(mut entries) = root else { return root };
        entries.insert(0, ("$schema".into(), dialect));
        if !schemas.all.is_empty() {
            let all = schemas.all.into_iter().map(|one| (one.name.into(), one.schema)).collect();
            entries.push(("$defs".into(), Json::Object(all)));
        }
        Json::Object(entries)
    }
}

/// A schema with only a type.
pub fn of_type(name: &'static str) -> Json<'static> {
    Json::Object(vec![("type".into(), name.into())])
}

/// The schema of an object while its fields come together, those of flattened structs too.
#[derive(Default)]
pub struct Shape {
    properties: Vec<(std::borrow::Cow<'static, str>, Json<'static>)>,
    required: Vec<Json<'static>>,
    others: Option<Json<'static>>,
}

impl Shape {
    /// With the key that names the variant.
    pub fn tagged(tag: &'static str, name: Option<&'static str>) -> Self {
        let mut shape = Self::default();
        let schema = name.map_or_else(|| of_type("string"), |name| Json::Object(Vec::new()).with("const", name));
        shape.field(tag, schema, true);
        shape
    }

    pub fn field(&mut self, name: &'static str, schema: Json<'static>, is_needed: bool) {
        self.properties.push((name.into(), schema));
        if is_needed {
            self.required.push(name.into());
        }
    }

    /// What a flattened map takes.
    pub fn others(&mut self, schema: Json<'static>) {
        self.others = Some(schema);
    }

    pub fn end(self, is_loose: bool) -> Json<'static> {
        let mut schema = of_type("object").with("properties", Json::Object(self.properties));
        if !self.required.is_empty() {
            schema = schema.with("required", Json::List(self.required));
        }
        match (self.others, is_loose) {
            (Some(others), _) => schema.with("additionalProperties", others),
            (None, false) => schema.with("additionalProperties", false),
            (None, true) => schema,
        }
    }
}

/// With the documentation of a struct or a field.
pub fn described(schema: Json<'static>, lines: &[&str]) -> Json<'static> {
    let text = lines.iter().map(|line| line.trim()).collect::<Vec<_>>().join("\n");
    if text.is_empty() { schema } else { schema.with("description", text) }
}

pub fn one_of(names: &[&'static str]) -> Json<'static> {
    Json::Object(Vec::new()).with("enum", names.to_vec())
}

pub fn any_of(mut schemas: Vec<Json<'static>>) -> Json<'static> {
    if schemas.len() == 1 { schemas.remove(0) } else { Json::Object(Vec::new()).with("anyOf", Json::List(schemas)) }
}

/// The schema of `{ "Name": … }`.
pub fn holds(name: &'static str, schema: Json<'static>) -> Json<'static> {
    let mut shape = Shape::default();
    shape.field(name, schema, true);
    shape.end(false)
}

pub fn tuple(schemas: Vec<Json<'static>>) -> Json<'static> {
    let count = schemas.len();
    of_type("array").with("prefixItems", Json::List(schemas)).with("items", false).with("minItems", count)
}

pub fn value_of<T: Uxv>(value: &T) -> Json<'static> {
    Json::parse(&value.to_json()).map(Json::into_owned).unwrap_or_default()
}

/// A limit as a number of JSON.
pub fn limit<T: crate::rules::Measured>(limit: T::Size) -> Json<'static> {
    Json::Number(format!("{limit:?}").into())
}

impl Json<'static> {
    /// Changes the schema of the items, also behind an `Option`.
    #[doc(hidden)]
    pub fn with_items(mut self, change: impl Fn(Json<'static>) -> Json<'static>) -> Self {
        fn find<'a>(schema: &'a mut Json<'static>) -> Option<&'a mut Json<'static>> {
            let Json::Object(entries) = schema else { return None };
            let place = entries.iter().position(|(key, _)| key == "items" || key == "anyOf")?;
            let (key, value) = &mut entries[place];
            match (&**key, value) {
                ("anyOf", Json::List(all)) => all.iter_mut().find_map(find),
                (_, items) => Some(items),
            }
        }
        if let Some(items) = find(&mut self) {
            *items = change(std::mem::take(items));
        }
        self
    }
}
