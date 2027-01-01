//! Bytes on their way between Rust and native code, which speak JSON.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// Bytes for native code and from it: a picture in a [`Database`](crate::Database),
/// a message of a [`socket_bytes`](crate::socket_bytes), or an argument and the
/// answer of a module of your own, where Swift, Kotlin and JavaScript see them
/// as a text in base64.
///
/// ```
/// use uxide::prelude::*;
///
/// let step = Sql::new("INSERT INTO pictures (data) VALUES (?)").bind(Bytes(vec![137, 80, 78, 71]));
/// # let text = serde_json::to_string(&Bytes(vec![137, 80, 78, 71])).unwrap();
/// # assert_eq!(text, "\"iVBORw==\"");
/// # assert_eq!(serde_json::from_str::<Bytes>(&text).unwrap().0, [137, 80, 78, 71]);
/// # drop(step);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Bytes(pub Vec<u8>);

/// Marks bytes among the values of a database, where a text is a text.
pub(crate) const MARK: &str = "$bytes";

impl From<Vec<u8>> for Bytes {
    fn from(bytes: Vec<u8>) -> Self {
        Bytes(bytes)
    }
}

impl From<&[u8]> for Bytes {
    fn from(bytes: &[u8]) -> Self {
        Bytes(bytes.to_vec())
    }
}

impl From<Bytes> for Vec<u8> {
    fn from(bytes: Bytes) -> Self {
        bytes.0
    }
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Bytes> for Value {
    fn from(bytes: Bytes) -> Self {
        serde_json::json!({ MARK: base64(&bytes.0) })
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&base64(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = value.as_str().or_else(|| value[MARK].as_str());
        text.and_then(from_base64).map(Bytes).ok_or_else(|| serde::de::Error::custom("expected bytes in base64"))
    }
}

impl<W> uxv::Part<W> for Bytes {}

impl uxv::Uxv for Bytes {
    fn read(json: uxv::Json<'_>, at: &mut uxv::Check) -> Option<Self> {
        let bytes = json.as_text().and_then(from_base64).map(Bytes);
        if bytes.is_none() {
            at.issue("type", Some("bytes in base64".into()));
        }
        bytes
    }

    fn write(&self, out: &mut String) {
        uxv::made::write_as_text(&base64(&self.0), out);
    }

    fn schema(_: &mut uxv::Schemas) -> uxv::Json<'static> {
        uxv::of_type("string").with("contentEncoding", "base64")
    }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let byte = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for position in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * position) & 63) as usize];
            text.push(if position <= three.len() { letter as char } else { '=' });
        }
    }
    text
}

/// `None` for a text that is not base64.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let letters = text.trim_end_matches('=').as_bytes();
    let mut bytes = Vec::with_capacity(letters.len() * 3 / 4);
    for four in letters.chunks(4) {
        let mut bits = 0;
        for letter in four {
            let number = match letter {
                b'A'..=b'Z' => letter - b'A',
                b'a'..=b'z' => letter - b'a' + 26,
                b'0'..=b'9' => letter - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            bits = bits << 6 | u32::from(number);
        }
        bits <<= 6 * (4 - four.len());
        let all = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
        // One letter alone is not even a byte.
        bytes.extend_from_slice(all.get(..four.len().checked_sub(1).filter(|count| *count > 0)?)?);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{base64, from_base64};

    #[test]
    fn bytes_become_base64_and_come_back() {
        for (bytes, text) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj"), ("abcd", "YWJjZA==")] {
            assert_eq!(base64(bytes.as_bytes()), text);
            assert_eq!(from_base64(text).as_deref(), Some(bytes.as_bytes()));
        }
        assert_eq!(base64(&[0xFB, 0xFF, 0xFE]), "+//+");
        assert_eq!(from_base64("+//+").unwrap(), [0xFB, 0xFF, 0xFE]);
        assert_eq!(from_base64("a b"), None);
        assert_eq!(from_base64("YWJjZ"), None);
    }
}
