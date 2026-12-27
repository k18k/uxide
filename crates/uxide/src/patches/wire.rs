//! Values as bytes, for what goes between an app and its packages. Both sides know the type,
//! so there are no names in it: a number is written in as few bytes as it needs, and a list
//! begins with its length. What comes from the other side is never trusted to be right.

use std::fmt;

use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor};
use serde::ser::{self, Serialize};

pub fn write(value: &impl Serialize) -> Vec<u8> {
    let mut writer = Writer(Vec::new());
    // A type can refuse to be written, such as a map without a length. Nothing here does,
    // and a property that does shows it in the first test.
    if let Err(Wrong(why)) = value.serialize(&mut writer) {
        panic!("a value cannot go to the other part of the app: {why}");
    }
    writer.0
}

pub fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let mut reader = Reader(bytes);
    let value = T::deserialize(&mut reader).map_err(|Wrong(why)| why)?;
    if reader.0.is_empty() { Ok(value) } else { Err(format!("{} bytes are left over", reader.0.len())) }
}

#[derive(Debug)]
struct Wrong(String);

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Wrong {}

impl ser::Error for Wrong {
    fn custom<T: fmt::Display>(why: T) -> Self {
        Wrong(why.to_string())
    }
}

impl de::Error for Wrong {
    fn custom<T: fmt::Display>(why: T) -> Self {
        Wrong(why.to_string())
    }
}

struct Writer(Vec<u8>);

impl Writer {
    /// Seven bits in each byte, the lowest first. The highest bit says that more follow.
    fn number(&mut self, mut number: u128) {
        while number > 0x7f {
            self.0.push(number as u8 | 0x80);
            number >>= 7;
        }
        self.0.push(number as u8);
    }

    /// Small negative numbers are short, too.
    fn signed(&mut self, number: i128) {
        self.number(((number << 1) ^ (number >> 127)) as u128);
    }
}

macro_rules! write_numbers {
    ($($name:ident $kind:ty, $how:ident as $wide:ty;)*) => {
        $(fn $name(self, value: $kind) -> Result<(), Wrong> {
            self.$how(value as $wide);
            Ok(())
        })*
    };
}

impl ser::Serializer for &mut Writer {
    type Ok = ();
    type Error = Wrong;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    write_numbers! {
        serialize_u8 u8, number as u128;
        serialize_u16 u16, number as u128;
        serialize_u32 u32, number as u128;
        serialize_u64 u64, number as u128;
        serialize_u128 u128, number as u128;
        serialize_i8 i8, signed as i128;
        serialize_i16 i16, signed as i128;
        serialize_i32 i32, signed as i128;
        serialize_i64 i64, signed as i128;
        serialize_i128 i128, signed as i128;
    }

    fn serialize_bool(self, value: bool) -> Result<(), Wrong> {
        self.0.push(u8::from(value));
        Ok(())
    }

    fn serialize_f32(self, value: f32) -> Result<(), Wrong> {
        self.0.extend(value.to_le_bytes());
        Ok(())
    }

    fn serialize_f64(self, value: f64) -> Result<(), Wrong> {
        self.0.extend(value.to_le_bytes());
        Ok(())
    }

    fn serialize_char(self, value: char) -> Result<(), Wrong> {
        self.serialize_u32(value.into())
    }

    fn serialize_str(self, value: &str) -> Result<(), Wrong> {
        self.serialize_bytes(value.as_bytes())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), Wrong> {
        self.number(value.len() as u128);
        self.0.extend(value);
        Ok(())
    }

    fn serialize_none(self) -> Result<(), Wrong> {
        self.serialize_bool(false)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Wrong> {
        self.0.push(1);
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Wrong> {
        Ok(())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Wrong> {
        Ok(())
    }

    fn serialize_unit_variant(self, _: &'static str, index: u32, _: &'static str) -> Result<(), Wrong> {
        self.serialize_u32(index)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result<(), Wrong> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        index: u32,
        _: &'static str,
        value: &T,
    ) -> Result<(), Wrong> {
        self.number(index.into());
        value.serialize(self)
    }

    fn serialize_seq(self, length: Option<usize>) -> Result<Self, Wrong> {
        let length = length.ok_or_else(|| Wrong("a list does not know its length".into()))?;
        self.number(length as u128);
        Ok(self)
    }

    fn serialize_tuple(self, _: usize) -> Result<Self, Wrong> {
        Ok(self)
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Wrong> {
        Ok(self)
    }

    fn serialize_tuple_variant(self, _: &'static str, index: u32, _: &'static str, _: usize) -> Result<Self, Wrong> {
        self.number(index.into());
        Ok(self)
    }

    fn serialize_map(self, length: Option<usize>) -> Result<Self, Wrong> {
        self.serialize_seq(length)
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Wrong> {
        Ok(self)
    }

    fn serialize_struct_variant(self, _: &'static str, index: u32, _: &'static str, _: usize) -> Result<Self, Wrong> {
        self.number(index.into());
        Ok(self)
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

macro_rules! write_parts {
    ($($kind:ident $part:ident;)*) => {
        $(impl ser::$kind for &mut Writer {
            type Ok = ();
            type Error = Wrong;

            fn $part<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Wrong> {
                value.serialize(&mut **self)
            }

            fn end(self) -> Result<(), Wrong> {
                Ok(())
            }
        })*
    };
}

write_parts! {
    SerializeSeq serialize_element;
    SerializeTuple serialize_element;
    SerializeTupleStruct serialize_field;
    SerializeTupleVariant serialize_field;
}

macro_rules! write_fields {
    ($($kind:ident)*) => {
        $(impl ser::$kind for &mut Writer {
            type Ok = ();
            type Error = Wrong;

            fn serialize_field<T: Serialize + ?Sized>(&mut self, _: &'static str, value: &T) -> Result<(), Wrong> {
                value.serialize(&mut **self)
            }

            /// Without names nobody could tell which one is missing.
            fn skip_field(&mut self, name: &'static str) -> Result<(), Wrong> {
                Err(Wrong(format!("the field `{name}` is left out sometimes (`skip_serializing_if`)")))
            }

            fn end(self) -> Result<(), Wrong> {
                Ok(())
            }
        })*
    };
}

write_fields!(SerializeStruct SerializeStructVariant);

impl ser::SerializeMap for &mut Writer {
    type Ok = ();
    type Error = Wrong;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Wrong> {
        key.serialize(&mut **self)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Wrong> {
        value.serialize(&mut **self)
    }

    fn end(self) -> Result<(), Wrong> {
        Ok(())
    }
}

struct Reader<'de>(&'de [u8]);

impl<'de> Reader<'de> {
    fn take(&mut self, count: usize) -> Result<&'de [u8], Wrong> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or_else(|| Wrong("the bytes end too early".into()))?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, Wrong> {
        Ok(self.take(1)?[0])
    }

    fn number(&mut self) -> Result<u128, Wrong> {
        let mut number = 0;
        for shift in (0..128).step_by(7) {
            let byte = self.byte()?;
            let part = u128::from(byte & 0x7f);
            if part << shift >> shift != part {
                break;
            }
            number |= part << shift;
            if byte & 0x80 == 0 {
                return Ok(number);
            }
        }
        Err(Wrong("a number is too large".into()))
    }

    fn signed(&mut self) -> Result<i128, Wrong> {
        let number = self.number()?;
        Ok((number >> 1) as i128 ^ -((number & 1) as i128))
    }

    fn fits<T, N: TryInto<T>>(number: N) -> Result<T, Wrong> {
        number.try_into().map_err(|_| Wrong("a number is too large for its type".into()))
    }

    fn bytes(&mut self) -> Result<&'de [u8], Wrong> {
        let length = Self::fits(self.number()?)?;
        self.take(length)
    }

    fn text(&mut self) -> Result<&'de str, Wrong> {
        std::str::from_utf8(self.bytes()?).map_err(|_| Wrong("a text is damaged".into()))
    }

    fn flag(&mut self) -> Result<bool, Wrong> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(Wrong(format!("{other} is neither yes nor no"))),
        }
    }
}

macro_rules! read_numbers {
    ($($name:ident $visit:ident $how:ident;)*) => {
        $(fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
            visitor.$visit(Reader::fits(self.$how()?)?)
        })*
    };
}

impl<'de> de::Deserializer<'de> for &mut Reader<'de> {
    type Error = Wrong;

    read_numbers! {
        deserialize_u8 visit_u8 number;
        deserialize_u16 visit_u16 number;
        deserialize_u32 visit_u32 number;
        deserialize_u64 visit_u64 number;
        deserialize_u128 visit_u128 number;
        deserialize_i8 visit_i8 signed;
        deserialize_i16 visit_i16 signed;
        deserialize_i32 visit_i32 signed;
        deserialize_i64 visit_i64 signed;
        deserialize_i128 visit_i128 signed;
    }

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Wrong> {
        Err(Wrong("a type has to see its value to know what it is, such as one with `#[serde(untagged)]`".into()))
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        self.deserialize_any(visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        self.deserialize_any(visitor)
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_bool(self.flag()?)
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        let mut bytes = [0; 4];
        bytes.copy_from_slice(self.take(4)?);
        visitor.visit_f32(f32::from_le_bytes(bytes))
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(self.take(8)?);
        visitor.visit_f64(f64::from_le_bytes(bytes))
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        let letter = char::from_u32(Reader::fits(self.number()?)?);
        visitor.visit_char(letter.ok_or_else(|| Wrong("a letter is damaged".into()))?)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_borrowed_str(self.text()?)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_borrowed_bytes(self.bytes()?)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        if self.flag()? { visitor.visit_some(self) } else { visitor.visit_none() }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _: &'static str, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        let left = Reader::fits(self.number()?)?;
        visitor.visit_seq(Parts { reader: self, left })
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, left: usize, visitor: V) -> Result<V::Value, Wrong> {
        visitor.visit_seq(Parts { reader: self, left })
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        left: usize,
        visitor: V,
    ) -> Result<V::Value, Wrong> {
        self.deserialize_tuple(left, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Wrong> {
        let left = Reader::fits(self.number()?)?;
        visitor.visit_map(Parts { reader: self, left })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Wrong> {
        self.deserialize_tuple(fields.len(), visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Wrong> {
        visitor.visit_enum(self)
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

struct Parts<'a, 'de> {
    reader: &'a mut Reader<'de>,
    left: usize,
}

impl<'de> Parts<'_, 'de> {
    fn next<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Wrong> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        seed.deserialize(&mut *self.reader).map(Some)
    }

    /// Room is made for as many, so a damaged length must not ask for the whole memory.
    fn hint(&self) -> Option<usize> {
        Some(self.left.min(self.reader.0.len()))
    }
}

impl<'de> de::SeqAccess<'de> for Parts<'_, 'de> {
    type Error = Wrong;

    fn next_element_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Wrong> {
        self.next(seed)
    }

    fn size_hint(&self) -> Option<usize> {
        self.hint()
    }
}

impl<'de> de::MapAccess<'de> for Parts<'_, 'de> {
    type Error = Wrong;

    fn next_key_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, Wrong> {
        self.next(seed)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, Wrong> {
        seed.deserialize(&mut *self.reader)
    }

    fn size_hint(&self) -> Option<usize> {
        self.hint()
    }
}

impl<'de> de::EnumAccess<'de> for &mut Reader<'de> {
    type Error = Wrong;
    type Variant = Self;

    fn variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<(S::Value, Self), Wrong> {
        let index: u32 = Reader::fits(self.number()?)?;
        let variant = seed.deserialize(IntoDeserializer::<Wrong>::into_deserializer(index))?;
        Ok((variant, self))
    }
}

impl<'de> de::VariantAccess<'de> for &mut Reader<'de> {
    type Error = Wrong;

    fn unit_variant(self) -> Result<(), Wrong> {
        Ok(())
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value, Wrong> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, length: usize, visitor: V) -> Result<V::Value, Wrong> {
        de::Deserializer::deserialize_tuple(self, length, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(self, fields: &'static [&'static str], visitor: V) -> Result<V::Value, Wrong> {
        de::Deserializer::deserialize_tuple(self, fields.len(), visitor)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Serialize};

    use super::{read, write};

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    enum Kind {
        Nothing,
        One(i64),
        Two(String, Option<Box<Kind>>),
        Named { list: Vec<Kind>, by_name: BTreeMap<String, u16> },
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Whole {
        numbers: (u8, u16, u32, u64, u128, i8, i16, i32, i64, i128),
        parts: (f32, f64, bool, char, ()),
        kind: Kind,
        raw: Vec<u8>,
        array: [Option<bool>; 3],
    }

    fn whole() -> Whole {
        let kinds = vec![Kind::Nothing, Kind::One(-1), Kind::Two("Żółw".into(), Some(Box::new(Kind::One(i64::MIN))))];
        Whole {
            numbers: (u8::MAX, 300, u32::MAX, u64::MAX, u128::MAX, i8::MIN, -300, i32::MIN, i64::MIN, i128::MIN),
            parts: (-0.5, f64::MAX, true, '🐢', ()),
            kind: Kind::Named { list: kinds, by_name: BTreeMap::from([("a".into(), 1), (String::new(), u16::MAX)]) },
            raw: (0..=255).collect(),
            array: [None, Some(true), Some(false)],
        }
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        assert_eq!(read::<Whole>(&write(&whole())), Ok(whole()));
        for number in [0_i64, 1, -1, 63, 64, -64, -65, i64::MAX, i64::MIN] {
            assert_eq!(read::<i64>(&write(&number)), Ok(number));
        }
        for number in [f64::INFINITY, f64::MIN_POSITIVE, -0.0] {
            assert_eq!(read::<f64>(&write(&number)).map(f64::to_bits), Ok(number.to_bits()));
        }
        assert!(read::<f64>(&write(&f64::NAN)).unwrap().is_nan());
        assert_eq!(write(&(1_u64, -1_i32, true, "ab")), [1, 1, 1, 2, b'a', b'b']);
    }

    /// Whatever is damaged gives an error, and never a panic or a memory that is full.
    #[test]
    fn damaged_bytes_are_an_error() {
        let bytes = write(&whole());
        for length in 0..bytes.len() {
            assert!(read::<Whole>(&bytes[..length]).is_err(), "{length} bytes");
        }
        assert!(read::<Whole>(&[bytes.clone(), vec![0]].concat()).unwrap_err().contains("left over"));
        for at in 0..bytes.len() {
            for wrong in [0, 1, 0x7f, 0x80, 0xff] {
                let mut bytes = bytes.clone();
                bytes[at] = wrong;
                let _ = read::<Whole>(&bytes);
            }
        }
        assert!(read::<Vec<u64>>(&write(&u64::MAX)).is_err());
        assert!(read::<Vec<()>>(&[0xff; 40]).is_err());
        assert!(read::<u8>(&write(&256_u16)).is_err());
    }

    #[test]
    fn a_field_that_is_sometimes_left_out_is_refused() {
        #[derive(Serialize)]
        struct Skips {
            #[serde(skip_serializing_if = "Option::is_none")]
            name: Option<u8>,
        }
        assert_eq!(write(&Skips { name: Some(1) }), [1, 1]);
        let refused = std::panic::catch_unwind(|| write(&Skips { name: None }));
        let message = *refused.unwrap_err().downcast::<String>().unwrap();
        assert!(message.contains("`name` is left out sometimes"), "{message}");
    }
}
