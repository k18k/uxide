//! A database whose file is encrypted, with SQLCipher.

use uxide_macros::native_module;

use super::{Database, Rows, Sql};
use crate::module::Call;

/// The native half, under the name that tests and messages show.
pub mod native {
    use super::*;

    #[native_module(ios = "UxideEncryptedDatabase", android = "dev.uxide.EncryptedDatabase")]
    pub trait EncryptedDatabase {
        fn run(file: String, steps: Vec<Sql>) -> Result<Vec<Rows>, String>;
        fn encrypt_from(file: String, plain: String) -> Result<(), String>;
        fn is_lost(file: String) -> Result<bool, String>;
        fn delete(file: String) -> Result<(), String>;
    }
}

type Answer<T, List> = Call<native::EncryptedDatabase, Result<T, String>, List>;

/// A SQLite database whose file nobody can read without its key. Made by
/// [`Database::encrypted`].
#[derive(Debug, Clone, PartialEq)]
pub struct EncryptedDatabase {
    file: String,
}

impl Database {
    /// A database that is encrypted as a whole, with [SQLCipher]: also its
    /// journal, the names of its tables and its indexes. It works like the plain
    /// one, in a folder of its own.
    ///
    /// The key is made on the device when the file is, 256 random bits. The
    /// Keychain or the Keystore keeps it; no code of the app ever sees it.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// fn load(records: Signal<Vec<(i64, String)>>) {
    ///     let steps = vec![Sql::new("SELECT id, text FROM records WHERE id > ?").bind(0)];
    ///     let answer = Database::encrypted("records.db").run(steps);
    ///     answer.or(|| Err("not in a browser".into())).then(move |answer| {
    ///         match answer.and_then(|answers| answers[0].read()) {
    ///             Ok(rows) => records.set(rows),
    ///             Err(error) => alert("Could not read the records", &error),
    ///         }
    ///     });
    /// }
    /// # let app = uxide::headless::Headless::mount(|| {
    /// #     let records = signal(Vec::new());
    /// #     load(records);
    /// #     ux! { View { for (id, text) in records.get() { Text { "{id} {text}" } } } }
    /// # });
    /// # app.reply_native("EncryptedDatabase.run", uxv::json!([[[1, "Aspirin"]]]));
    /// # assert_eq!(app.texts(), ["1 Aspirin"]);
    /// ```
    ///
    /// The key does not leave the device, so the file is left out of backups
    /// too: on a new phone the database is empty. Keep what must not be lost on
    /// a server. An app that calls this contains SQLCipher, whose license wants
    /// to be named in the app.
    ///
    /// [SQLCipher]: https://www.zetetic.net/sqlcipher/
    #[inline]
    pub fn encrypted(file: impl Into<String>) -> EncryptedDatabase {
        EncryptedDatabase { file: file.into() }
    }
}

// All of these are `#[inline]`: a debug build for iOS sees from the compiled
// code whether the app needs SQLCipher, and must not find what nobody calls.
impl EncryptedDatabase {
    /// Runs the statements in one transaction, like [`Database::run`].
    #[inline]
    pub fn run<List>(&self, steps: Vec<Sql>) -> Answer<Vec<Rows>, List> {
        native::EncryptedDatabase::run(self.file.as_str(), steps)
    }

    /// Brings the tables up to date, like [`Database::migrate`].
    #[inline]
    pub async fn migrate(&self, changes: &[&str]) -> Result<(), String> {
        super::migrate(&self.file, changes, |steps| self.run(steps)).await
    }

    /// Moves a database that was not encrypted into this one, and then deletes
    /// it. Call it at every start, before anything else opens one of the two:
    /// it does nothing when `plain` is not there.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// const TABLES: &[&str] = &["CREATE TABLE records (id INTEGER PRIMARY KEY, text TEXT NOT NULL)"];
    ///
    /// async fn open() -> Result<(), String> {
    ///     let records = Database::encrypted("records.db");
    ///     records.encrypt_from("old.db").or(|| Ok(())).await?;
    ///     records.migrate(TABLES).await
    /// }
    /// # let app = uxide::headless::Headless::mount(|| { spawn(async { open().await.unwrap() }); "" });
    /// # assert!(app.reply_native("EncryptedDatabase.encryptFrom", ()));
    /// # assert!(app.reply_native("EncryptedDatabase.run", [vec![(1,)]]));
    /// ```
    ///
    /// After an error, or when the app is closed in the middle, `plain` is as it
    /// was. It is an error if both files have data: nothing is mixed or
    /// overwritten.
    #[inline]
    pub fn encrypt_from<List>(&self, plain: impl Into<String>) -> Answer<(), List> {
        native::EncryptedDatabase::encrypt_from(self.file.as_str(), plain)
    }

    /// Whether the file is there but its key is not, so that nobody can ever
    /// read it. Then every other call is an error, and only
    /// [`delete`](Self::delete) helps. Being unable to look, such as before the
    /// phone is unlocked for the first time, is an error and not `true`.
    #[inline]
    pub fn is_lost<List>(&self) -> Answer<bool, List> {
        native::EncryptedDatabase::is_lost(self.file.as_str())
    }

    /// Deletes the file and its key: when the user signs out, or to begin again
    /// after [`is_lost`](Self::is_lost). Uxide never does this by itself.
    #[inline]
    pub fn delete<List>(&self) -> Answer<(), List> {
        native::EncryptedDatabase::delete(self.file.as_str())
    }
}

#[cfg(all(test, not(any(uxide_gtk, uxide_windows))))]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    const TABLES: &[&str] = &["CREATE TABLE a (x)", "CREATE TABLE b (x)"];

    #[test]
    fn an_encrypted_database_runs_only_the_changes_it_has_not_seen() {
        let app = Headless::mount(|| {
            let ready = signal(false);
            spawn(async move { ready.set(Database::encrypted("records.db").migrate(TABLES).await.is_ok()) });
            ux! { Text { text: move || if ready.get() { "Ready" } else { "Waiting" }.to_string() } }
        });
        app.reply_native("EncryptedDatabase.run", [vec![(1,)]]);
        let last = app.native_calls().last().cloned().unwrap();
        assert!(last.starts_with("EncryptedDatabase.run(") && last.contains(r#""file":"records.db""#), "{last}");
        assert!(last.contains("TABLE b") && !last.contains("TABLE a") && last.contains("user_version = 2"), "{last}");
        app.reply_native("EncryptedDatabase.run", [(); 2].map(|()| Vec::<()>::new()));
        assert_eq!(app.texts(), ["Ready"]);
    }

    #[test]
    fn a_database_whose_key_is_gone_stays_until_the_app_deletes_it() {
        let app = Headless::mount(|| {
            let state = signal("");
            let records = Database::encrypted("records.db");
            let begin_again = {
                let records = records.clone();
                move || records.delete().then(move |done| state.set(if done.is_ok() { "Empty" } else { "Error" }))
            };
            records.is_lost().then(move |lost| state.set(if lost == Ok(true) { "Lost" } else { "Fine" }));
            ux! { View { Text { text: move || state.get().to_string() } Button { on_click: begin_again, "Begin again" } } }
        });
        app.reply_native("EncryptedDatabase.isLost", true);
        assert_eq!(app.texts()[0], "Lost");
        assert_eq!(app.native_calls().len(), 1);
        app.click("Begin again");
        app.reply_native("EncryptedDatabase.delete", ());
        assert_eq!(app.texts()[0], "Empty");
    }
}
