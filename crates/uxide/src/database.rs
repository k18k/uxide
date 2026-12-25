//! A database on the phone: SQLite, which iOS and Android have built in.

use serde::de::DeserializeOwned;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use uxide_macros::native_module;

/// One SQL statement and the values for its `?`.
///
/// Give values with `bind`, never by writing them into the text: a value with
/// a quote in it would change the statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Sql {
    text: String,
    values: Vec<Value>,
}

impl Sql {
    pub fn new(text: impl Into<String>) -> Self {
        Sql { text: text.into(), values: Vec::new() }
    }

    /// The value for the next `?`: a number, a text, a `bool` (stored as 0 or
    /// 1) or an `Option` of them.
    pub fn bind(mut self, value: impl Into<Value>) -> Self {
        self.values.push(match value.into() {
            Value::Bool(value) => i64::from(value).into(),
            value @ (Value::Array(_) | Value::Object(_)) => value.to_string().into(),
            value => value,
        });
        self
    }
}

impl Serialize for Sql {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut statement = serializer.serialize_struct("Sql", 2)?;
        statement.serialize_field("sql", &self.text)?;
        statement.serialize_field("values", &self.values)?;
        statement.end()
    }
}

/// The rows a statement returned; none for one that only changes something.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rows(pub Vec<Vec<Value>>);

impl Rows {
    /// The rows as tuples, with a type for each column.
    pub fn read<T: DeserializeOwned>(&self) -> Result<Vec<T>, String> {
        let row = |row: &Vec<Value>| serde_json::from_value(Value::Array(row.clone()));
        self.0.iter().map(row).collect::<Result<_, _>>().map_err(|error| format!("the columns are different: {error}"))
    }
}

impl<'de> Deserialize<'de> for Rows {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Rows)
    }
}

/// A SQLite database in the app's own folder.
///
/// A browser has none, so an app that is also for the web says what to do
/// there, such as asking a server.
///
/// ```
/// use uxide::prelude::*;
///
/// fn load(notes: Signal<Vec<(i64, String)>>) {
///     let steps = vec![
///         Sql::new("CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)"),
///         Sql::new("SELECT id, text FROM notes WHERE id > ?").bind(0),
///     ];
///     Database::run("notes.db", steps).or(|| Err("not in a browser".into())).then(move |answer| {
///         match answer.and_then(|answers| answers[1].read()) {
///             Ok(rows) => notes.set(rows),
///             Err(error) => alert("Could not read the notes", &error),
///         }
///     });
/// }
/// # let app = uxide::headless::Headless::mount(|| {
/// #     let notes = signal(Vec::new());
/// #     load(notes);
/// #     ux! { View { for (id, text) in notes.get() { Text { "{id} {text}" } } } }
/// # });
/// # app.reply_native("Database.run", [vec![], vec![(1, "Milk")]]);
/// # assert_eq!(app.texts(), ["1 Milk"]);
/// ```
#[native_module(ios = "UxideDatabase", android = "dev.uxide.Database")]
pub trait Database {
    /// Runs the statements in one transaction: all of them, or none if one
    /// fails. Answers with the rows of each. The file is created if it is not
    /// there; calls run one after another, away from the main thread.
    fn run(file: String, steps: Vec<Sql>) -> Result<Vec<Rows>, String>;
}
