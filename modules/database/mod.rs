//! A database on the phone: SQLite, which iOS and Android have built in.

use serde::de::DeserializeOwned;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use uxide_macros::native_module;

#[cfg(doc)]
use crate::bytes::Bytes;
use crate::bytes::MARK;
use crate::module::Call;

mod encrypted;

pub use encrypted::EncryptedDatabase;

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

    /// The value for the next `?`: a number, a text, [`Bytes`], a `bool`
    /// (stored as 0 or 1) or an `Option` of them. Read a column with bytes as
    /// `Bytes` too.
    pub fn bind(mut self, value: impl Into<Value>) -> Self {
        self.values.push(match value.into() {
            Value::Bool(value) => i64::from(value).into(),
            Value::Object(bytes) if bytes.len() == 1 && bytes.contains_key(MARK) => Value::Object(bytes),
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

#[cfg(all(uxide_desktop, target_os = "linux"))]
mod linux;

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
#[native_module(ios = "UxideDatabase", android = "dev.uxide.Database", linux = linux)]
pub trait Database {
    /// Runs the statements in one transaction: all of them, or none if one
    /// fails. Answers with the rows of each. The file is created if it is not
    /// there; calls run one after another, away from the main thread.
    fn run(file: String, steps: Vec<Sql>) -> Result<Vec<Rows>, String>;
}

impl Database {
    /// Brings the tables of `file` up to date. `changes` are all statements
    /// that ever changed them, oldest first, one in each text. Every phone runs
    /// those it has not run yet, in one transaction, so only add to the end and
    /// never change what a published app has run.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// const TABLES: &[&str] = &[
    ///     "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)",
    ///     // Since version 1.1:
    ///     "ALTER TABLE notes ADD COLUMN done INTEGER NOT NULL DEFAULT 0",
    /// ];
    ///
    /// #[component]
    /// fn App() -> impl IntoView {
    ///     let ready = signal(false);
    ///     spawn(async move {
    ///         match Database::migrate("notes.db", TABLES).await {
    ///             Ok(()) => ready.set(true),
    ///             Err(error) => alert("The notes cannot be opened", &error),
    ///         }
    ///     });
    ///     ux! { if ready.get() { Text { "Notes" } } else { Spinner {} } }
    /// }
    /// # let app = uxide::headless::Headless::mount(App);
    /// # app.reply_native("Database.run", [vec![(1,)]]);
    /// # assert!(app.native_calls().last().unwrap().contains("ADD COLUMN"));
    /// # app.reply_native("Database.run", [(); 2].map(|()| Vec::<()>::new()));
    /// # assert_eq!(app.texts(), ["Notes"]);
    /// ```
    ///
    /// SQLite keeps the count in `user_version`, as many other tools do. A file
    /// with a higher count, from a newer version of the app, is an error. So is
    /// a browser, which has no database.
    pub async fn migrate(file: impl Into<String>, changes: &[&str]) -> Result<(), String> {
        let file = file.into();
        migrate(&file, changes, |steps| Database::run(file.as_str(), steps)).await
    }
}

/// [`Database::migrate`] for any kind of database, which `run` calls.
async fn migrate<M>(
    file: &str,
    changes: &[&str],
    run: impl Fn(Vec<Sql>) -> Call<M, Result<Vec<Rows>, String>>,
) -> Result<(), String> {
    let missing = || Err("There is no database here".to_string());
    let answer = run(vec![Sql::new("PRAGMA user_version")]).or(missing).await?;
    let done = answer.first().and_then(|rows| rows.0.first()?.first()?.as_u64()).unwrap_or(0) as usize;
    if done > changes.len() {
        return Err(format!("`{file}` is from a newer version of the app"));
    }
    let mut steps: Vec<Sql> = changes[done..].iter().copied().map(Sql::new).collect();
    if !steps.is_empty() {
        steps.push(Sql::new(format!("PRAGMA user_version = {}", changes.len())));
        run(steps).or(missing).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Rows, Sql};
    use crate::Bytes;

    #[test]
    fn bytes_go_into_a_database_and_come_back() {
        let step = Sql::new("INSERT INTO pictures VALUES (?, ?)").bind(1).bind(Bytes(vec![0, 255]));
        let sent = serde_json::to_value(&step).unwrap();
        assert_eq!(sent["values"], serde_json::json!([1, { "$bytes": "AP8=" }]));
        let rows = Rows(vec![vec![1.into(), Bytes(vec![0, 255]).into()], vec![2.into(), serde_json::Value::Null]]);
        assert_eq!(rows.read::<(u32, Option<Bytes>)>().unwrap(), [(1, Some(Bytes(vec![0, 255]))), (2, None)]);
    }
}
