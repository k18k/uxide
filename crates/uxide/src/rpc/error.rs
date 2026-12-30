//! Why a procedure has no answer: what the server says to everybody, and errors with a type of their own.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Why a server does not do what it was asked for. The app gets the message as
/// the error, so write it for the person who uses the app.
///
/// Any other error becomes one with `?`. Then the app only hears that something
/// went wrong, and the reason goes to the log of the server, see `on_server_error`.
/// A function that several procedures call returns `Result<T, rpc::Refusal>`: then `?` works
/// in all of them.
///
/// ```
/// # use uxide::rpc::Refusal;
/// fn read_price(text: &str) -> Result<f64, Refusal> {
///     if text.is_empty() {
///         return Err(Refusal::new(422, "Type a price"));
///     }
///     Ok(text.parse()?)
/// }
/// assert_eq!(read_price("").unwrap_err().message, "Type a price");
/// assert_eq!(read_price("x").unwrap_err().status, 500);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub message: String,
    /// For the log only.
    #[cfg_attr(
        any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows),
        allow(dead_code)
    )]
    pub(super) cause: Option<String>,
}

pub(super) const WENT_WRONG: &str = "Something went wrong on the server";

impl Refusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Refusal { status, message: message.into(), cause: None }
    }

    /// A mistake of the server: the app gets a plain message with status 500, and
    /// `cause` goes to the log. `?` does the same for every error.
    pub fn internal(cause: impl fmt::Display) -> Self {
        Refusal { status: 500, message: WENT_WRONG.to_string(), cause: Some(cause.to_string()) }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

// Not an `Error` itself, since nothing could then turn every error into one.
impl<E: std::error::Error> From<E> for Refusal {
    fn from(error: E) -> Self {
        Refusal::internal(error)
    }
}

/// What a procedure returns: `rpc::Result<Todo>`, or `rpc::Result<Todo, AddError>` if the app has
/// something to do about an error.
pub type Result<T, E = Never> = std::result::Result<T, Error<E>>;

/// What stands in the `Err` of a procedure. `?` and `.into()` make it of:
///
/// - any `std::error::Error`: status 500, and the reason stays in the log of the server
/// - a [`Refusal`]: its status and its message
/// - the procedure's own error, with `derive(rpc::Error)`: it reaches the app with its type
pub struct Error<E = Never>(pub(super) Reason<E>);

pub(super) enum Reason<E> {
    Own(E),
    Refused(Refusal),
}

impl<E> Error<E> {
    #[doc(hidden)]
    pub fn own(error: E) -> Self {
        Error(Reason::Own(error))
    }
}

impl<E> From<Refusal> for Error<E> {
    fn from(refusal: Refusal) -> Self {
        Error(Reason::Refused(refusal))
    }
}

impl<E, X: std::error::Error> From<X> for Error<E> {
    fn from(error: X) -> Self {
        Error(Reason::Refused(Refusal::internal(error)))
    }
}

impl<E: fmt::Debug> fmt::Debug for Error<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Reason::Own(error) => error.fmt(f),
            Reason::Refused(refusal) => refusal.fmt(f),
        }
    }
}

/// The error of a procedure that has none of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Never {}

impl Serialize for Never {
    fn serialize<S: Serializer>(&self, _: S) -> std::result::Result<S::Ok, S::Error> {
        match *self {}
    }
}

impl<'de> Deserialize<'de> for Never {
    fn deserialize<D: Deserializer<'de>>(_: D) -> std::result::Result<Self, D::Error> {
        Err(serde::de::Error::custom("this procedure has no error of its own"))
    }
}

/// An error that reaches the app with its type. `derive(rpc::Error)` implements it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the error of a procedure",
    label = "this has no `derive(rpc::Error)`",
    note = "write `#[derive(Serialize, Deserialize, rpc::Error)]` at `{Self}`"
)]
pub trait OwnError: Serialize + DeserializeOwned + 'static {
    /// What to say where nobody knows the type.
    #[doc(hidden)]
    fn text(&self) -> Option<String>;
}

impl OwnError for Never {
    fn text(&self) -> Option<String> {
        match *self {}
    }
}

/// Finds the text of an error that has one. `(&&Text(&error)).text()` takes the
/// first of the two that fits the type, which only works where the type is known.
#[doc(hidden)]
pub struct Text<'a, E>(pub &'a E);

#[doc(hidden)]
pub trait HasText {
    fn text(&self) -> Option<String>;
}

impl<E: fmt::Display> HasText for &Text<'_, E> {
    fn text(&self) -> Option<String> {
        Some(self.0.to_string())
    }
}

#[doc(hidden)]
pub trait HasNoText {
    fn text(&self) -> Option<String>;
}

impl<E> HasNoText for Text<'_, E> {
    fn text(&self) -> Option<String> {
        None
    }
}
