//! The data of a document, as it comes from outside.

use crate::{Error, Pdf};

/// What a document with `#[pdf]` can take as its input: [`Json`](crate::Json),
/// `Yaml`, a `String` or a `Vec<u8>`. Implement it to read another format.
pub trait FromInput: Sized {
    fn from_input(input: Vec<u8>) -> Result<Self, Error>;
}

impl FromInput for Vec<u8> {
    fn from_input(input: Vec<u8>) -> Result<Self, Error> {
        Ok(input)
    }
}

impl FromInput for String {
    fn from_input(input: Vec<u8>) -> Result<Self, Error> {
        String::from_utf8(input).map_err(|_| Error::Input("it is not text in UTF-8".into()))
    }
}

macro_rules! input_format {
    ($(#[$about:meta])* $name:ident, $feature:literal, $title:literal, $read:expr) => {
        $(#[$about])*
        #[cfg(feature = $feature)]
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name<T>(pub T);

        #[cfg(feature = $feature)]
        impl<T: serde::de::DeserializeOwned> FromInput for $name<T> {
            fn from_input(input: Vec<u8>) -> Result<Self, Error> {
                let text = String::from_input(input)?;
                // Some programs on Windows begin a file with this mark.
                let text = text.trim_start_matches('\u{feff}');
                let read: fn(&str) -> Result<T, String> = $read;
                read(text).map($name).map_err(|error| Error::Input(format!("{}: {error}", $title)))
            }
        }

        #[cfg(feature = $feature)]
        impl<T> std::ops::Deref for $name<T> {
            type Target = T;
            fn deref(&self) -> &T {
                &self.0
            }
        }
    };
}

input_format! {
    /// Input in JSON, for any type with `#[derive(Deserialize)]`. Its fields can be
    /// read directly: `input.month`.
    Json, "json", "JSON", |text| serde_json::from_str(text).map_err(|error| error.to_string())
}
input_format! {
    /// Input in YAML, with the feature `yaml`.
    Yaml, "yaml", "YAML", |text| serde_saphyr::from_str(text).map_err(|error| error.to_string())
}

/// A function that makes a document from nothing or from one input.
#[diagnostic::on_unimplemented(
    message = "this cannot be built into a command or a module",
    note = "`generators!` takes functions with `#[pdf]` that have no parameter, or one that is `Json<T>`, `Yaml<T>`, `String` or `Vec<u8>`"
)]
pub trait Make<Input> {
    #[doc(hidden)]
    const TAKES_INPUT: bool;
    #[doc(hidden)]
    fn make(&self, input: Vec<u8>) -> Result<Pdf, Error>;
}

impl<F: Fn() -> Pdf> Make<()> for F {
    const TAKES_INPUT: bool = false;
    fn make(&self, _: Vec<u8>) -> Result<Pdf, Error> {
        Ok(self())
    }
}

impl<F: Fn(I) -> Pdf, I: FromInput> Make<(I,)> for F {
    const TAKES_INPUT: bool = true;
    fn make(&self, input: Vec<u8>) -> Result<Pdf, Error> {
        Ok(self(I::from_input(input)?))
    }
}

type MakePdf = Box<dyn Fn(Vec<u8>) -> Result<Pdf, Error>>;

/// A document that a command or a module can make. `generators!` writes these.
pub struct Generator {
    pub(crate) name: &'static str,
    pub(crate) takes_input: bool,
    pub(crate) make: MakePdf,
}

impl Generator {
    pub fn new<Input, M: Make<Input> + 'static>(name: &'static str, make: M) -> Generator {
        Generator { name, takes_input: M::TAKES_INPUT, make: Box::new(move |input| make.make(input)) }
    }
}
