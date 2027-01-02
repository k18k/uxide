#![doc = include_str!("../README.md")]
// Clippy does not see that they are `const` already, where the system has no thread locals of its own.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

// So that `#[derive(Uxv)]` works in here too.
extern crate self as uxv;

mod errors;
mod field;
mod json;
mod object;
mod own;
mod rules;
mod schema;
mod serve;
mod types;

pub use errors::{Check, Errors, Issue, Step};
pub use field::{Field, Path, Place, Spot};
pub use json::{Json, ToJson};
pub use own::{Data, Part};
pub use schema::{Schemas, of_type};
pub use types::Key;
/// Reads, writes and checks a struct or an enum: see [the crate](crate).
pub use uxv_macros::Uxv;

/// What the code of the macro calls. It may change with every version.
#[doc(hidden)]
pub mod made {
    pub use crate::field::{List, Nested};
    pub use crate::json::{Given, GivenData, GivenInto, GivenRef, GivenRefRef, Saved, write_text};
    pub use crate::object::*;
    pub use crate::own::{Alone, late, of_all, rule};
    pub use crate::rules::*;
    pub use crate::schema::{Shape, any_of, described, holds, limit, one_of, tuple, value_of};
    pub use crate::serve::*;
    pub use crate::types::{exact, read_text, write_as_text};
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` does not know how to be JSON",
    label = "has no `Uxv`",
    note = "a type of yours takes `#[derive(Uxv)]`. A field with one of another library takes `#[uxv(text)]` if that is a text in JSON, and `#[uxv(with = a_module)]` if not"
)]
/// Data that is JSON outside of the program. `#[derive(Uxv)]` writes this for your structs and enums.
pub trait Uxv: Sized {
    /// Reads it, and says what is wrong through `at`. `None` if there is too much wrong to make one.
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self>;

    /// Writes it as JSON at the end of `out`.
    fn write(&self, out: &mut String);

    /// What it looks like, as JSON Schema.
    fn schema(schemas: &mut Schemas) -> Json<'static>;

    /// Runs the rules for what is in it, but for those that read the whole.
    fn check_in(&self, _at: &mut Check) {}

    /// What `null` stands for, if it may stand there.
    fn null() -> Option<Self> {
        None
    }

    /// What a field is that is not there, if that is allowed.
    fn missing() -> Option<Self> {
        None
    }

    /// Whether a field with it is left out.
    fn is_missing(&self) -> bool {
        false
    }

    /// Reads JSON and checks it. Everything that is wrong comes at once.
    fn from_json(text: &str) -> Result<Self, Errors>
    where
        Self: Part<made::Alone>,
    {
        Self::from_value(Json::parse(text)?)
    }

    /// The same for data that was JSON before, or comes from another format.
    fn from_value(json: Json<'_>) -> Result<Self, Errors>
    where
        Self: Part<made::Alone>,
    {
        let mut at = Check::default();
        let value = Self::read(json, &mut at);
        if let Some(value) = &value {
            value.walk(&made::Alone, &mut at);
        }
        at.end(value)
    }

    fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    /// The same as any JSON, to look into it.
    fn to_value(&self) -> Json<'static> {
        made::value_of(self)
    }

    /// Runs the rules for a value that your program has made itself. [`from_json`](Self::from_json) has done it.
    fn check(&self) -> Result<(), Errors>
    where
        Self: Part<made::Alone>,
    {
        let mut at = Check::default();
        self.check_in(&mut at);
        self.walk(&made::Alone, &mut at);
        at.end(Some(()))
    }

    /// What its JSON looks like, for other programs: JSON Schema, draft 2020-12. Your own rules are not in it.
    fn json_schema() -> Json<'static> {
        Schemas::whole::<Self>()
    }
}
