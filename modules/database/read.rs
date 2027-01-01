//! Reads rows into types of the app. SQLite has fewer types than Rust: a `bool` comes back as 0 or 1, and what
//! [`Sql::bind`](super::Sql::bind) has written as JSON is a text. So the JSON Schema of the type says what a cell is.

use std::borrow::Cow;

use uxv::{Errors, Json, Uxv};

/// A tuple, or a struct whose fields stand in the order of the columns.
pub(super) fn row<T: Uxv>(cells: &[Json<'static>]) -> Result<T, Errors> {
    let whole = T::json_schema();
    let schema = resolved(&whole, &whole);
    let json = match &schema["properties"] {
        Json::Object(fields) => {
            let cell = |(index, value): (usize, &Json<'static>)| match fields.get(index) {
                Some((name, kind)) => (name.clone(), cell(value, kind, &whole)),
                // More columns than fields are a mistake, which the type finds.
                None => (format!("column {}", index + 1).into(), value.clone()),
            };
            Json::Object(cells.iter().enumerate().map(cell).collect())
        }
        _ => {
            let kind = |index| match schema["prefixItems"].at(index) {
                Some(kind) => kind,
                None => &schema["items"],
            };
            Json::List(cells.iter().enumerate().map(|(index, value)| cell(value, kind(index), &whole)).collect())
        }
    };
    // Strict about names, so that a column too many is found; rules are for what comes in, not for what is there.
    let mut at = uxv::Check::default();
    let value = T::read(json, &mut at);
    match (value, at.end(Some(()))) {
        (Some(value), Ok(())) => Ok(value),
        (Some(value), Err(errors)) if errors.0.iter().all(|issue| issue.code != "additionalProperties") => Ok(value),
        (_, Err(errors)) => Err(errors),
        (None, Ok(())) => Err(uxv::Issue::new("type", Some("a row".into())).into()),
    }
}

/// The names of the fields of a struct, in their order.
pub(super) fn fields<T: Uxv>() -> Vec<Cow<'static, str>> {
    let whole = T::json_schema();
    resolved(&whole, &whole)["properties"].entries().iter().map(|(name, _)| name.clone()).collect()
}

/// What a `$ref` stands for.
fn resolved<'a>(schema: &'a Json<'static>, whole: &'a Json<'static>) -> &'a Json<'static> {
    match schema["$ref"].as_text() {
        Some("#") => whole,
        Some(name) => &whole["$defs"][name.rsplit('/').next().unwrap_or_default()],
        None => schema,
    }
}

/// Whether the type can be one of these, also behind an `Option`.
fn can_be(schema: &Json<'static>, whole: &Json<'static>, names: &[&str]) -> bool {
    let schema = resolved(schema, whole);
    let is = |kind: &Json<'static>| kind.as_text().is_some_and(|kind| names.contains(&kind));
    is(&schema["type"])
        || schema["type"].items().iter().any(is)
        || ["anyOf", "oneOf"].iter().any(|all| schema[*all].items().iter().any(|one| can_be(one, whole, names)))
}

fn cell(value: &Json<'static>, schema: &Json<'static>, whole: &Json<'static>) -> Json<'static> {
    match value {
        Json::Number(number) if can_be(schema, whole, &["boolean"]) => match &**number {
            "0" => Json::Bool(false),
            "1" => Json::Bool(true),
            _ => value.clone(),
        },
        // JSON in a text, for what only JSON can hold.
        Json::Text(text) if can_be(schema, whole, &["array", "object"]) => match Json::parse(text) {
            Ok(inside @ (Json::List(_) | Json::Object(_))) => inside.into_owned(),
            _ => value.clone(),
        },
        _ => value.clone(),
    }
}
