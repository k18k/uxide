//! What a type looks like in bytes, as a text. Both sides of the boundary have to agree on
//! it, and a patch comes from later source code: a field more would be read as garbage.
//!
//! The type is asked to read itself from something that writes down each question. An enum
//! is asked once for each of its variants.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor};

/// The type, and then every struct and enum in it: `Vec<Item>; Item { name: String }`.
pub fn shape_of<T: DeserializeOwned>() -> String {
    let world = World::default();
    let mut shape = String::new();
    // Each round finds one more variant of some enum.
    for _ in 0..10_000 {
        shape.clear();
        let result = T::deserialize(Asked { world: &world, shape: &mut shape, depth: 0, place: String::new() });
        if result.is_err() && world.tries_another_text() {
            continue;
        }
        if world.enums.borrow().values().all(|variants| variants.iter().all(|(_, found)| found.is_some())) {
            break;
        }
    }
    let mut parts = vec![shape];
    for (name, definitions) in world.structs.into_inner() {
        parts.extend(definitions.into_iter().map(|fields| format!("{name} {{ {fields} }}")));
    }
    for (name, variants) in world.enums.into_inner() {
        let variants: Vec<String> =
            variants.into_iter().map(|(own, found)| format!("{own}{}", found.unwrap_or_default())).collect();
        parts.push(format!("enum {name} {{ {} }}", variants.join(", ")));
    }
    parts.join("; ")
}

/// The variants of an enum with what is in them, once that is known.
type Variants = Vec<(&'static str, Option<String>)>;

#[derive(Default)]
struct World {
    /// More than one if two types have the same name.
    structs: RefCell<BTreeMap<&'static str, BTreeSet<String>>>,
    enums: RefCell<BTreeMap<&'static str, Variants>>,
    /// The types around the one that is asked now.
    around: RefCell<Vec<&'static str>>,
    /// Which of [`TEXTS`] a place gets, and the place that was asked last if it was a text.
    texts: RefCell<BTreeMap<String, usize>>,
    last: RefCell<Option<String>>,
}

/// A type that reads itself from a text can be picky: a date, an address.
const TEXTS: [&str; 10] = [
    "a",
    "",
    "0",
    "2026-01-01",
    "00:00",
    "00:00:00",
    "2026-01-01T00:00:00Z",
    "00000000-0000-0000-0000-000000000000",
    "https://a.example",
    "127.0.0.1",
];

impl World {
    /// Whether the last question was a text for which there is another one to try.
    fn has_another_text(&self) -> bool {
        let last = self.last.borrow();
        last.as_ref().is_some_and(|place| self.texts.borrow().get(place).copied().unwrap_or(0) + 1 < TEXTS.len())
    }

    fn tries_another_text(&self) -> bool {
        let has = self.has_another_text();
        if let Some(place) = self.last.take().filter(|_| has) {
            *self.texts.borrow_mut().entry(place).or_default() += 1;
        }
        has
    }
}

/// Deep enough for real types, and an end for those that contain themselves.
const DEEP: usize = 12;

struct Asked<'a> {
    world: &'a World,
    shape: &'a mut String,
    depth: usize,
    /// Where it stands in the type.
    place: String,
}

#[derive(Debug)]
struct Stop;

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the type does not like what it was given")
    }
}

impl std::error::Error for Stop {}

impl de::Error for Stop {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Stop
    }
}

macro_rules! plain {
    ($($ask:ident $visit:ident $name:literal $value:expr;)*) => {
        $(fn $ask<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
            self.shape.push_str($name);
            self.world.last.take();
            visitor.$visit($value)
        })*
    };
}

impl<'de> de::Deserializer<'de> for Asked<'_> {
    type Error = Stop;

    plain! {
        deserialize_bool visit_bool "bool" true;
        deserialize_i8 visit_i8 "i8" 1;
        deserialize_i16 visit_i16 "i16" 1;
        deserialize_i32 visit_i32 "i32" 1;
        deserialize_i64 visit_i64 "i64" 1;
        deserialize_i128 visit_i128 "i128" 1;
        deserialize_u8 visit_u8 "u8" 1;
        deserialize_u16 visit_u16 "u16" 1;
        deserialize_u32 visit_u32 "u32" 1;
        deserialize_u64 visit_u64 "u64" 1;
        deserialize_u128 visit_u128 "u128" 1;
        deserialize_f32 visit_f32 "f32" 1.0;
        deserialize_f64 visit_f64 "f64" 1.0;
        deserialize_char visit_char "char" 'a';
        deserialize_bytes visit_borrowed_bytes "bytes" b"a";
        deserialize_byte_buf visit_borrowed_bytes "bytes" b"a";
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.shape.push_str("String");
        let text = TEXTS[self.world.texts.borrow().get(&self.place).copied().unwrap_or(0)];
        self.world.last.replace(Some(self.place));
        visitor.visit_borrowed_str(text)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.deserialize_str(visitor)
    }

    /// A type that has to see its bytes to know what they are. The format of the boundary
    /// cannot carry one, so it fails here as it would there.
    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Stop> {
        self.shape.push_str("any");
        self.world.last.take();
        Err(Stop)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.deserialize_any(visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.deserialize_any(visitor)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.shape.push_str("()");
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Stop> {
        self.shape.push_str(name);
        visitor.visit_unit()
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        if self.depth > DEEP {
            return visitor.visit_none();
        }
        self.around("Option<", ">", |inner| visitor.visit_some(inner))
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Stop> {
        self.around(&format!("{name}("), ")", |inner| visitor.visit_newtype_struct(inner))
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        if self.depth > DEEP {
            return visitor.visit_seq(Parts::new(self.world, 0, self.depth, &self.place));
        }
        self.shape.push_str("Vec<");
        let mut parts = Parts::new(self.world, 1, self.depth, &self.place);
        let result = visitor.visit_seq(&mut parts);
        self.shape.push_str(&parts.found.join(", "));
        self.shape.push('>');
        result
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, count: usize, visitor: V) -> Result<V::Value, Stop> {
        let mut parts = Parts::new(self.world, count, self.depth, &self.place);
        let result = visitor.visit_seq(&mut parts);
        self.shape.push_str(&format!("({count}: {})", parts.found.join(", ")));
        result
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        count: usize,
        visitor: V,
    ) -> Result<V::Value, Stop> {
        self.shape.push_str(name);
        self.deserialize_tuple(count, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        if self.depth > DEEP {
            return visitor.visit_map(Parts::new(self.world, 0, self.depth, &self.place));
        }
        self.shape.push_str("Map<");
        let mut parts = Parts::new(self.world, 2, self.depth, &self.place);
        let result = visitor.visit_map(&mut parts);
        self.shape.push_str(&parts.found.join(", "));
        self.shape.push('>');
        result
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Stop> {
        self.shape.push_str(name);
        let is_inside_itself = self.world.around.borrow().contains(&name);
        self.world.around.borrow_mut().push(name);
        let mut parts = Parts::new(self.world, fields.len(), self.depth, &self.place);
        let result = visitor.visit_seq(&mut parts);
        self.world.around.borrow_mut().pop();
        if !is_inside_itself && !(result.is_err() && self.world.has_another_text()) {
            // After a field that refused its value, the others are only names.
            let fields: Vec<String> = fields
                .iter()
                .enumerate()
                .map(|(at, field)| format!("{field}: {}", parts.found.get(at).map_or("?", String::as_str)))
                .collect();
            self.world.structs.borrow_mut().entry(name).or_default().insert(fields.join(", "));
        }
        result
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Stop> {
        self.shape.push_str(name);
        let chosen = {
            let mut enums = self.world.enums.borrow_mut();
            let known = enums.entry(name).or_insert_with(|| variants.iter().map(|own| (*own, None)).collect());
            let unknown = known.iter().position(|(_, found)| found.is_none());
            let simple = known.iter().position(|(_, found)| found.as_deref() == Some(""));
            // Deep inside of itself only a variant that ends it helps.
            let chosen = if self.depth > DEEP { simple.or(unknown) } else { unknown.or(simple) };
            chosen.unwrap_or(0)
        };
        if self.depth > 4 * DEEP {
            return Err(Stop);
        }
        let place = format!("{}/{name}:{chosen}", self.place);
        let variant = Variant { world: self.world, name, at: chosen, depth: self.depth, place };
        let result = visitor.visit_enum(variant);
        if result.is_err() && self.world.has_another_text() {
            return result;
        }
        // Also one that has failed is known now, or this would never end.
        if let Some(variants) = self.world.enums.borrow_mut().get_mut(name)
            && let Some((_, found)) = variants.get_mut(chosen)
        {
            found.get_or_insert_with(|| "(?)".to_string());
        }
        result
    }

    /// As the format of the boundary, which writes types like dates as bytes.
    fn is_human_readable(&self) -> bool {
        false
    }
}

impl Asked<'_> {
    fn around<T>(self, before: &str, after: &str, ask: impl FnOnce(Asked<'_>) -> Result<T, Stop>) -> Result<T, Stop> {
        self.shape.push_str(before);
        let result =
            ask(Asked { world: self.world, shape: self.shape, depth: self.depth + 1, place: self.place + "/in" });
        self.shape.push_str(after);
        result
    }
}

/// The parts of a list, a tuple or a struct.
struct Parts<'a> {
    world: &'a World,
    left: usize,
    depth: usize,
    found: Vec<String>,
    place: String,
}

impl<'a> Parts<'a> {
    fn new(world: &'a World, left: usize, depth: usize, place: &str) -> Self {
        Parts { world, left, depth: depth + 1, found: Vec::new(), place: place.to_string() }
    }

    fn next<'de, S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, Stop> {
        let mut shape = String::new();
        let result = seed.deserialize(Asked {
            world: self.world,
            shape: &mut shape,
            depth: self.depth,
            place: format!("{}/{}", self.place, self.found.len()),
        });
        self.found.push(shape);
        result
    }
}

impl<'de> de::SeqAccess<'de> for Parts<'_> {
    type Error = Stop;

    fn next_element_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Stop> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        self.next(seed).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

impl<'de> de::MapAccess<'de> for Parts<'_> {
    type Error = Stop;

    fn next_key_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Stop> {
        self.next_element(seed)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, Stop> {
        self.left = self.left.saturating_sub(1);
        self.next(seed)
    }
}

impl Parts<'_> {
    fn next_element<'de, S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Stop> {
        de::SeqAccess::next_element_seed(self, seed)
    }
}

struct Variant<'a> {
    world: &'a World,
    name: &'static str,
    at: usize,
    depth: usize,
    place: String,
}

impl Variant<'_> {
    fn found(&self, shape: String) {
        if let Some(variants) = self.world.enums.borrow_mut().get_mut(self.name) {
            variants[self.at].1.get_or_insert(shape);
        }
    }

    fn parts<T>(&self, count: usize, ask: impl FnOnce(&mut Parts<'_>) -> Result<T, Stop>) -> Result<T, Stop> {
        let mut parts = Parts::new(self.world, count, self.depth, &self.place);
        let result = ask(&mut parts);
        if result.is_err() && self.world.has_another_text() {
            return result;
        }
        self.found(format!("({})", parts.found.join(", ")));
        result
    }
}

impl<'de> de::EnumAccess<'de> for Variant<'_> {
    type Error = Stop;
    type Variant = Self;

    fn variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<(S::Value, Self), Stop> {
        let chosen = seed.deserialize((self.at as u32).into_deserializer())?;
        Ok((chosen, self))
    }
}

impl<'de> de::VariantAccess<'de> for Variant<'_> {
    type Error = Stop;

    fn unit_variant(self) -> Result<(), Stop> {
        self.found(String::new());
        Ok(())
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value, Stop> {
        self.parts(1, |parts| parts.next(seed))
    }

    fn tuple_variant<V: Visitor<'de>>(self, count: usize, visitor: V) -> Result<V::Value, Stop> {
        self.parts(count, |parts| visitor.visit_seq(parts))
    }

    fn struct_variant<V: Visitor<'de>>(self, fields: &'static [&'static str], visitor: V) -> Result<V::Value, Stop> {
        let mut parts = Parts::new(self.world, fields.len(), self.depth, &self.place);
        let result = visitor.visit_seq(&mut parts);
        if result.is_err() && self.world.has_another_text() {
            return result;
        }
        let named: Vec<String> =
            fields.iter().zip(&parts.found).map(|(name, shape)| format!("{name}: {shape}")).collect();
        self.found(format!(" {{ {} }}", named.join(", ")));
        result
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::num::NonZeroU8;

    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    #[allow(dead_code)]
    enum Paid {
        Not,
        Cash(u32),
        Card { number: String, bank: Option<Box<Paid>> },
        Split(Vec<Paid>, bool),
    }

    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct Order {
        id: NonZeroU8,
        lines: Vec<(String, f64)>,
        paid: Paid,
        after: Option<Box<Order>>,
        notes: HashMap<String, Vec<u8>>,
    }

    #[test]
    fn a_shape_has_every_field_and_every_variant() {
        assert_eq!(shape_of::<Vec<Option<bool>>>(), "Vec<Option<bool>>");
        assert_eq!(
            shape_of::<Order>(),
            "Order; Order { id: u8, lines: Vec<(2: String, f64)>, paid: Paid, after: Option<Order>, \
             notes: Map<String, Vec<u8>> }; enum Paid { Not, Cash(u32), Card { number: String, bank: Option<Paid> }, \
             Split(Vec<Paid>, bool) }"
        );
    }

    #[test]
    fn a_type_that_refuses_everything_still_has_a_shape() {
        struct Never;
        impl<'de> Deserialize<'de> for Never {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                String::deserialize(from)?;
                Err(de::Error::custom("no"))
            }
        }
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct With {
            never: Never,
            later: u32,
        }
        assert_eq!(shape_of::<With>(), "With; With { never: String, later: ? }");
    }

    #[test]
    fn a_picky_text_does_not_hide_what_comes_after_it() {
        struct Picky<const YEAR: bool>;
        impl<'de, const YEAR: bool> Deserialize<'de> for Picky<YEAR> {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                let text = String::deserialize(from)?;
                let fits = if YEAR { text == "2026-01-01" } else { text == "00:00" };
                fits.then_some(Picky).ok_or_else(|| de::Error::custom("no"))
            }
        }
        #[derive(Deserialize)]
        #[allow(dead_code)]
        enum When {
            Never,
            At(Picky<true>, Picky<false>, u8),
        }
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct Meeting {
            when: When,
            ends: Option<Picky<false>>,
            room: u32,
        }
        assert_eq!(
            shape_of::<Meeting>(),
            "Meeting; Meeting { when: When, ends: Option<String>, room: u32 }; enum When { Never, At(String, String, u8) }"
        );
    }
}
