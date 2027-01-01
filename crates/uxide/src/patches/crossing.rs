//! Values of the app on their way between a package and its base: as JSON, which every type with `#[derive(Uxv)]` can
//! be. What Uxide itself says goes another way, see [`wire`](super::wire).

use std::borrow::Cow;
use std::fmt::Write;

use uxv::made::exact;
use uxv::{Errors, Json, Uxv};

pub fn write(value: &impl Uxv) -> Vec<u8> {
    exact(|| value.to_json()).into_bytes()
}

pub fn read<T: Uxv>(bytes: &[u8]) -> Result<T, Errors> {
    exact(|| crate::data::told(&String::from_utf8_lossy(bytes)))
}

/// Bytes from the other side. Their shape was compared before anything ran.
pub fn known<T: Uxv>(bytes: &[u8]) -> T {
    read(bytes).unwrap_or_else(|error| panic!("both sides have the same shape, but {error}"))
}

/// What a type looks like, and then every struct and enum in it: `[Item]; Item { name: string, count?: 0.. }`. Both
/// sides of the boundary have to agree on it, since a patch comes from later source code.
pub fn shape_of<T: Uxv>() -> String {
    let schema = T::json_schema();
    let mut shape = part(&schema);
    for (name, one) in schema["$defs"].entries() {
        let _ = write!(shape, "; {name} {}", part(one));
    }
    shape
}

/// Without what says nothing about the data itself, such as the words about a field.
fn part(schema: &Json<'_>) -> String {
    if let Some(name) = schema["$ref"].as_text() {
        return name.rsplit('/').next().unwrap_or_default().to_string();
    }
    let all = |list: &Json<'_>, between: &str| list.items().iter().map(part).collect::<Vec<_>>().join(between);
    let mut shape = match schema["type"].as_text() {
        Some("object") => {
            let is_needed = |name: &str| schema["required"].items().iter().any(|own| *own == name);
            let field = |(name, one): &(Cow<'_, str>, Json<'_>)| {
                let mark = if is_needed(name) { "" } else { "?" };
                format!("{name}{mark}: {}", part(one))
            };
            let mut fields: Vec<String> = schema["properties"].entries().iter().map(field).collect();
            if let others @ Json::Object(_) = &schema["additionalProperties"] {
                fields.push(format!("…: {}", part(others)));
            }
            format!("{{ {} }}", fields.join(", "))
        }
        Some("array") if schema.get("prefixItems").is_some() => format!("({})", all(&schema["prefixItems"], ", ")),
        Some("array") => format!("[{}]", part(&schema["items"])),
        // How large it can be is a part of the type.
        Some("integer") => {
            let end = |name: &str| schema.get(name).map(Json::to_string).unwrap_or_default();
            format!("{}..{}", end("minimum"), end("maximum"))
        }
        Some(kind) => kind.to_string(),
        None if schema.get("anyOf").is_some() => all(&schema["anyOf"], " | "),
        None if schema.get("enum").is_some() || schema.get("const").is_some() => String::new(),
        None => "any".to_string(),
    };
    for name in ["enum", "const"] {
        if let Some(own) = schema.get(name) {
            let _ = write!(shape, "{own}");
        }
    }
    shape
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[derive(Debug, PartialEq, Uxv)]
    enum Paid {
        Not,
        Cash(u32),
        Card { number: String, bank: Option<Box<Paid>> },
    }

    /// Words, which are no part of the shape.
    #[derive(Debug, PartialEq, Uxv)]
    struct Order {
        id: u8,
        lines: Vec<(String, f64)>,
        paid: Paid,
        #[uxv(label = "After")]
        after: Option<Box<Order>>,
        notes: HashMap<String, i64>,
    }

    #[test]
    fn a_shape_has_every_field_and_every_variant() {
        assert_eq!(shape_of::<Vec<Option<bool>>>(), "[boolean | null]");
        assert_eq!(
            shape_of::<Order>(),
            "Order; Order { id: 0..255, lines: [(string, number)], paid: Paid, after?: Order | null, \
             notes: { …: -9223372036854775808..9223372036854775807 } }; \
             Paid [\"Not\"] | { Cash: 0..4294967295 } | { Card: { number: string, bank?: Paid | null } }"
        );
        assert_ne!(shape_of::<u8>(), shape_of::<u32>());
    }

    #[test]
    fn a_value_comes_back_as_it_was() {
        let order = |after| Order {
            id: 7,
            lines: vec![("Żółw 🐢".into(), 0.1), ("\n".into(), f64::INFINITY), ("".into(), -0.0)],
            paid: Paid::Card { number: "1".into(), bank: Some(Box::new(Paid::Cash(3))) },
            after,
            notes: HashMap::from([("a".into(), i64::MIN)]),
        };
        let whole = order(Some(Box::new(order(None))));
        assert_eq!(known::<Order>(&write(&whole)), whole);
        assert!(known::<f64>(&write(&f64::NAN)).is_nan());
        assert_eq!(known::<Vec<f32>>(&write(&vec![f32::NEG_INFINITY, 1.5])), [f32::NEG_INFINITY, 1.5]);
        // Elsewhere JSON has neither of them.
        assert_eq!((f64::NAN.to_json(), f64::from_json("\"NaN\"").is_err()), ("null".into(), true));
        assert!(read::<u8>(&write(&300_u32)).is_err());
    }
}
