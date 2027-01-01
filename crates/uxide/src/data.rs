//! How the app reads JSON that comes from elsewhere: from a server, from native code, from its own storage.

use uxv::{Check, Errors, Json, ToJson, Uxv};

/// Reads what somebody else has written. It may be newer than this app: what is unknown here, or breaks a rule of this
/// version, is no reason to show nothing.
pub(crate) fn told_value<T: Uxv>(json: Json<'_>) -> Result<T, Errors> {
    let mut at = Check::default();
    match T::read(json, &mut at) {
        Some(value) => Ok(value),
        None => at.end(None),
    }
}

pub(crate) fn told<T: Uxv>(text: &str) -> Result<T, Errors> {
    told_value(Json::parse(text)?)
}

pub(crate) fn told_bytes<T: Uxv>(bytes: &[u8]) -> Result<T, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    told(text).map_err(|error| error.to_string())
}

pub(crate) fn text_of(value: &impl ToJson) -> String {
    let mut out = String::new();
    value.append_to(&mut out);
    out
}

/// Any JSON, and `null` for what is none.
pub(crate) fn any(text: &str) -> Json<'static> {
    Json::parse(text).map(Json::into_owned).unwrap_or_default()
}

/// A type that native code reads and writes in its own way: with what makes one of any JSON, and the JSON of one.
macro_rules! by_hand {
    ($kind:ty, |$json:ident| $read:expr, |$value:ident| $write:expr) => {
        uxv::plain!($kind);

        impl uxv::Uxv for $kind {
            fn read(json: uxv::Json<'_>, at: &mut uxv::Check) -> Option<Self> {
                let $json = &json;
                let value: Option<Self> = $read;
                if value.is_none() {
                    at.issue("type", Some(stringify!($kind).into()));
                }
                value
            }

            fn write(&self, out: &mut String) {
                let $value = self;
                out.push_str(&uxv::Json::from($write).to_string());
            }

            fn schema(_: &mut uxv::Schemas) -> uxv::Json<'static> {
                true.into()
            }
        }
    };
}
pub(crate) use by_hand;
