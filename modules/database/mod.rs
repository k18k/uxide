//! A database on the phone: SQLite, which iOS and Android have built in.

use uxide_macros::native_module;
use uxv::{Json, json};

#[cfg(doc)]
use crate::bytes::Bytes;
use crate::bytes::MARK;
use crate::module::Call;

mod encrypted;
mod read;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
pub(crate) mod sqlite;

pub use encrypted::EncryptedDatabase;

/// One SQL statement and the values for its `?`.
///
/// Give values with `bind`, never by writing them into the text: a value with
/// a quote in it would change the statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Sql {
    text: String,
    values: Vec<Json<'static>>,
}

impl Sql {
    pub fn new(text: impl Into<String>) -> Self {
        Sql { text: text.into(), values: Vec::new() }
    }

    /// Adds `entry` to a table. The names of its fields are the names of the columns: each field
    /// is bound like with [`bind`](Self::bind), and a list or a struct in it is stored as JSON.
    ///
    /// ```
    /// # use uxide::Sql;
    /// #[derive(uxv::Uxv)]
    /// struct Note { id: String, text: Option<String>, done: bool }
    ///
    /// let note = Note { id: "a".into(), text: None, done: true };
    /// let by_hand = Sql::new(r#"INSERT INTO "notes" ("id", "text", "done") VALUES (?, ?, ?)"#);
    /// assert_eq!(Sql::insert("notes", &note), by_hand.bind("a").bind(None::<String>).bind(true));
    /// ```
    ///
    /// # Panics
    ///
    /// If `entry` has no named fields.
    #[track_caller]
    pub fn insert(table: &str, entry: &impl uxv::Uxv) -> Self {
        Self::write_entry("INSERT", table, entry)
    }

    /// Like [`insert`](Self::insert), and takes the place of a row with the same key.
    #[track_caller]
    pub fn insert_or_replace(table: &str, entry: &impl uxv::Uxv) -> Self {
        Self::write_entry("INSERT OR REPLACE", table, entry)
    }

    /// For `Headless`, which gets the calls as a phone does.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    pub(crate) fn from_call(step: &Json<'_>) -> Self {
        crate::data::told_value(step.clone()).unwrap_or_else(|_| Sql::new(""))
    }

    #[track_caller]
    fn write_entry<T: uxv::Uxv>(how: &str, table: &str, entry: &T) -> Self {
        let Json::Object(mut given) = entry.to_value() else {
            panic!("only a struct with named fields can be a row of `{table}`");
        };
        // JSON leaves out a `None`, and a column without a value would get its default in place of NULL.
        let mut fields = Vec::new();
        for name in read::fields::<T>() {
            let place = given.iter().position(|(own, _)| *own == name);
            fields.push((name, place.map_or(Json::Null, |place| given.remove(place).1)));
        }
        fields.extend(given);
        assert!(!fields.is_empty(), "only a struct with named fields can be a row of `{table}`");
        let quoted = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
        let names: Vec<_> = fields.iter().map(|(name, _)| quoted(name)).collect();
        let marks = vec!["?"; fields.len()].join(", ");
        let text = format!("{how} INTO {} ({}) VALUES ({marks})", quoted(table), names.join(", "));
        fields.into_iter().fold(Sql::new(text), |sql, (_, value)| sql.bind(value))
    }

    /// The value for the next `?`: a number, a text, [`Bytes`], a `bool`
    /// (stored as 0 or 1) or an `Option` of them. Read a column with bytes as
    /// `Bytes` too.
    pub fn bind(mut self, value: impl Into<Json<'static>>) -> Self {
        self.values.push(match value.into() {
            Json::Bool(value) => i64::from(value).into(),
            bytes @ Json::Object(_) if bytes.entries().len() == 1 && bytes.get(MARK).is_some() => bytes,
            value @ (Json::List(_) | Json::Object(_)) => value.to_string().into(),
            value => value,
        });
        self
    }
}

impl From<&str> for Sql {
    fn from(text: &str) -> Self {
        Sql::new(text)
    }
}

crate::data::by_hand!(
    Sql,
    |step| Some(Sql { text: step["sql"].as_text()?.into(), values: owned(&step["values"]) }),
    |own| json!({ "sql": &own.text, "values": own.values.clone() })
);

fn owned(list: &Json<'_>) -> Vec<Json<'static>> {
    list.items().iter().cloned().map(Json::into_owned).collect()
}

/// The rows a statement returned; none for one that only changes something.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rows(pub Vec<Vec<Json<'static>>>);

impl Rows {
    /// The rows as tuples or structs, with a type for each column. The fields of a struct take the
    /// columns in their order, whatever they are called: name them in the `SELECT` in that order,
    /// and not with `*`.
    ///
    /// ```
    /// # use uxide::Rows;
    /// #[derive(uxv::Uxv, Debug, PartialEq)]
    /// struct Note { id: String, text: Option<String>, done: bool }
    ///
    /// // What "SELECT id, text, done FROM notes" gives: a `bool` is 0 or 1 in SQLite.
    /// let rows = Rows(vec![vec!["a".into(), "Milk".into(), 1.into()]]);
    /// assert_eq!(rows.read(), Ok(vec![Note { id: "a".into(), text: Some("Milk".into()), done: true }]));
    /// ```
    pub fn read<T: uxv::Uxv>(&self) -> Result<Vec<T>, String> {
        self.0
            .iter()
            .map(|row| read::row(row))
            .collect::<Result<_, _>>()
            .map_err(|error| format!("the columns are different: {error}"))
    }
}

crate::data::by_hand!(
    Rows,
    |rows| matches!(rows, Json::List(_)).then(|| Rows(rows.items().iter().map(owned).collect())),
    |own| own.0.clone()
);

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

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
/// # app.reply_native("Database.run", uxv::json!([[], [[1, "Milk"]]]));
/// # assert_eq!(app.texts(), ["1 Milk"]);
/// ```
#[native_module(ios = "UxideDatabase", android = "dev.uxide.Database", gtk = gtk, windows = windows, mac)]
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
    let done = answer.first().and_then(|rows| rows.0.first()?.first()?.as_number::<u64>()).unwrap_or(0) as usize;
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
    fn a_struct_goes_into_a_table_and_comes_back() {
        #[derive(uxv::Uxv, Debug, PartialEq, Clone)]
        enum Kind {
            Plain,
            Due { day: u32 },
        }
        #[derive(uxv::Uxv, Debug, PartialEq, Clone)]
        struct Id(i64);
        #[derive(uxv::Uxv, Debug, PartialEq, Clone)]
        struct Note {
            id: Id,
            order: Option<bool>,
            done: bool,
            price: f64,
            tags: Vec<String>,
            kind: Kind,
            other: Option<Kind>,
            picture: Bytes,
        }
        let first = Note {
            id: Id(1),
            order: Some(false),
            done: true,
            price: 2.0,
            tags: vec!["a".into(), "\"b\"".into()],
            kind: Kind::Due { day: 3 },
            other: None,
            picture: Bytes(vec![0, 255]),
        };
        let second =
            Note { id: Id(2), order: None, done: false, kind: Kind::Plain, other: Some(Kind::Plain), ..first.clone() };
        let table = "CREATE TABLE notes (id INTEGER PRIMARY KEY, \"order\", done, price, tags, kind, other, picture)";
        let changed = Note { price: 0.5, ..first.clone() };
        let steps = [
            table.into(),
            Sql::insert("notes", &first),
            Sql::insert("notes", &second),
            Sql::insert_or_replace("notes", &changed),
            "SELECT id, \"order\", done, price, tags, kind, other, picture FROM notes ORDER BY id".into(),
        ];
        #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
        {
            let answers = super::sqlite::Connection::open(":memory:").unwrap().run(&steps).unwrap();
            assert_eq!(answers[4].read::<Note>().unwrap(), [changed, second]);
        }
    }

    #[test]
    fn a_flag_is_a_bool_only_when_it_is_0_or_1() {
        let rows = |value: i64| Rows(vec![vec!["a".into(), value.into()]]);
        assert_eq!(rows(1).read::<(String, bool)>().unwrap(), [("a".to_string(), true)]);
        assert_eq!(rows(0).read::<(String, Option<bool>)>().unwrap(), [("a".to_string(), Some(false))]);
        assert!(rows(2).read::<(String, bool)>().is_err());
        assert_eq!(rows(1).read::<(String, i64)>().unwrap(), [("a".to_string(), 1)]);
        let error = rows(1).read::<(String,)>().unwrap_err();
        assert!(error.starts_with("the columns are different"), "{error}");
        assert!(rows(1).read::<(String, bool, bool)>().is_err());
    }

    #[test]
    #[should_panic(expected = "only a struct with named fields can be a row of `notes`")]
    fn a_tuple_has_no_names_for_the_columns() {
        Sql::insert("notes", &(1, 2));
    }

    #[test]
    fn bytes_go_into_a_database_and_come_back() {
        let step = Sql::new("INSERT INTO pictures VALUES (?, ?)").bind(1).bind(Bytes(vec![0, 255]));
        let sent = uxv::Uxv::to_value(&step);
        assert_eq!(sent["values"], uxv::json!([1, { "$bytes": "AP8=" }]));
        let rows = Rows(vec![vec![1.into(), Bytes(vec![0, 255]).into()], vec![2.into(), uxv::Json::Null]]);
        assert_eq!(rows.read::<(u32, Option<Bytes>)>().unwrap(), [(1, Some(Bytes(vec![0, 255]))), (2, None)]);
    }
}
