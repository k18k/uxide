# A database on the phone

This page shows how to keep records in a database on the phone, plain or encrypted. Since 0.1.1.

[`storage`](device.md#storage) is for settings. For records that the app keeps and searches offline there is SQLite, which iOS and Android have built in:

```rust
use uxide::prelude::*;

const FILE: &str = "notes.db";

/// Adds a note and loads all of them, newest first.
fn add_note(text: String, notes: Signal<Vec<(i64, String)>>) {
    let steps = vec![
        Sql::new("CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)"),
        Sql::new("INSERT INTO notes (text) VALUES (?)").bind(text),
        Sql::new("SELECT id, text FROM notes ORDER BY id DESC"),
    ];
    Database::run(FILE, steps).or(|| Err("There is no database here.".into())).then(move |answer| {
        match answer.and_then(|answers| answers[2].read()) {
            Ok(rows) => notes.set(rows),
            Err(error) => alert("Not saved", &error),
        }
    });
}
# let app = uxide::headless::Headless::mount(|| {
#     let notes = signal(Vec::new());
#     add_note("Milk".into(), notes);
#     ux! { View { for (id, text) in notes.get() { Text { "{id} {text}" } } } }
# });
# app.reply_native("Database.run", [vec![], vec![], vec![(1, "Milk")]]);
# assert_eq!(app.texts(), ["1 Milk"]);
```

- The statements of one `run` are one transaction: all of them happen, or none if one fails.
- Give values with `bind`, one for each `?`. Never write them into the text: a quote in a value would change the statement.
- The answer has the rows of each statement. `read` turns them into tuples; use `Option` for a column that may be `NULL`.
- Columns hold whole numbers, fractions, texts and [`Bytes`](https://docs.rs/uxide/latest/uxide/struct.Bytes.html): `.bind(Bytes(data))`, and `read::<(i64, Bytes)>()`. Since 0.1.2: `Bytes`. A `bool` is stored as 0 or 1, and reads as a `bool` again since the next version. Large pictures are better kept as files.
- Calls run one after another, away from the main thread, so the app does not stutter.

## One struct for a table

`Sql::insert` and `Sql::insert_or_replace` take anything with `Serialize` that has named fields: their names are the names of the columns. `read` gives the struct back. Since the next version.

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Note {
    id: String,
    text: Option<String>,
    done: bool,
    tags: Vec<String>,
}

async fn save(note: Note) -> Result<Vec<Note>, String> {
    let steps = vec![
        Sql::new("CREATE TABLE IF NOT EXISTS notes (id TEXT PRIMARY KEY, text TEXT, done INTEGER, tags TEXT)"),
        Sql::insert_or_replace("notes", &note),
        Sql::new("SELECT id, text, done, tags FROM notes"),
    ];
    Database::run("notes.db", steps).or(|| Err("There is no database here.".into())).await?[2].read()
}
# let note = Note { id: "a".into(), text: None, done: true, tags: vec!["home".into()] };
# let (own, read) = (note.clone(), uxide::signal(Vec::new()));
# let app = uxide::headless::Headless::mount(move || { spawn(async move { read.set(save(own).await.unwrap()) }); "" });
# app.use_database();
# assert_eq!(read.get(), [note]);
```

- `read` goes by the order of the columns, not by their names. So write them in the `SELECT` in the order of the fields, and not `*`.
- A list or a struct in a field is stored as JSON.

## When the tables change

List every statement that ever changed the tables, and let `migrate` run those that this phone has not run yet. It counts them in SQLite's own `user_version`. Since 0.1.2.

```rust
use uxide::prelude::*;

const TABLES: &[&str] = &[
    "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)",
    // Since version 1.1:
    "ALTER TABLE notes ADD COLUMN done INTEGER NOT NULL DEFAULT 0",
];

#[component]
fn App() -> impl IntoView {
    let ready = signal(false);
    spawn(async move {
        match Database::migrate("notes.db", TABLES).await {
            Ok(()) => ready.set(true),
            Err(error) => alert("The notes cannot be opened", &error),
        }
    });
    ux! {
        if ready.get() {
            Text { "Notes" }
        } else {
            Spinner {}
        }
    }
}
# let app = uxide::headless::Headless::mount(App);
# app.reply_native("Database.run", [vec![(2,)]]);
# assert_eq!(app.texts(), ["Notes"]);
```

- Only add to the end of the list. A published statement has run on somebody's phone and must stay as it is.
- One text holds one statement. All new ones run in one transaction: after an error the tables are as before.

## A damaged file

A file can be damaged, by a full disk or a fault in the storage of the phone. `run` and `migrate` answer with an error then, on every platform, and the file stays where it is, so that something can still be saved from it. Until 0.4.1 Android deleted such a file and went on with an empty one.

Tell the user, and offer to begin again only if there is a copy elsewhere or they agree to lose the data.

## An encrypted database

The files of an app are encrypted by the phone as long as it is locked, and other apps cannot read them. That is enough for most apps. For records that nobody may read even with a copy of the files, such as those of patients, encrypt the whole database. Since 0.3.

```rust
use uxide::prelude::*;

const TABLES: &[&str] = &["CREATE TABLE records (id INTEGER PRIMARY KEY, text TEXT NOT NULL)"];

async fn add_record(text: String) -> Result<Vec<(i64, String)>, String> {
    let records = Database::encrypted("records.db");
    records.migrate(TABLES).await?;
    let steps = vec![
        Sql::new("INSERT INTO records (text) VALUES (?)").bind(text),
        Sql::new("SELECT id, text FROM records ORDER BY id DESC"),
    ];
    records.run(steps).or(|| Err("There is no database here.".into())).await?[1].read()
}
# let app = uxide::headless::Headless::mount(|| {
#     let records = signal(Vec::new());
#     spawn(async move { records.set(add_record("Aspirin".into()).await.unwrap()) });
#     ux! { View { for (id, text) in records.get() { Text { "{id} {text}" } } } }
# });
# app.reply_native("EncryptedDatabase.run", [vec![(1,)]]);
# app.reply_native("EncryptedDatabase.run", [vec![], vec![(1, "Aspirin")]]);
# assert_eq!(app.texts(), ["1 Aspirin"]);
```

`run` and `migrate` work as they do for a plain database. The file, with its journal and the names of its tables, is encrypted by [SQLCipher](https://www.zetetic.net/sqlcipher/) with AES-256.

- **The key** is 256 random bits, made on the phone together with the file. The Keychain keeps it on iOS; on Android it is in a file, encrypted with a key that never leaves the Keystore. Your code never sees it, and it is in no message.
- **Backups** leave the file out, since the key does not leave the phone: on a new phone the database is empty. Keep what must not be lost on a server.
- **A file without its key** cannot be read by anybody, for example when a tool has copied the app's files to another phone. Every call is an error then, and nothing is deleted. `is_lost()` tells this case from others, and `delete()` removes the file with its key, so that the app can begin again. Ask the user first. `delete()` is also for signing out.
- The names are apart from those of plain databases: `Database::run("records.db", …)` opens another file.

### From a plain database

`encrypt_from` moves a database that an earlier version of the app has made. Call it at every start, before anything opens one of the two files:

```rust
use uxide::prelude::*;

# const TABLES: &[&str] = &["CREATE TABLE records (id INTEGER PRIMARY KEY, text TEXT NOT NULL)"];
async fn open() -> Result<(), String> {
    let records = Database::encrypted("records.db");
    records.encrypt_from("notes.db").or(|| Ok(())).await?;
    records.migrate(TABLES).await
}
# let app = uxide::headless::Headless::mount(|| { spawn(async { open().await.unwrap() }); "" });
# assert!(app.reply_native("EncryptedDatabase.encryptFrom", ()));
# assert!(app.reply_native("EncryptedDatabase.run", [vec![(1,)]]));
```

It copies everything with the `user_version`, looks whether the copy is whole, and only then deletes the old file. After an error, or when the app is closed in between, the old one is still there and the next start tries again. Without an old file it does nothing. It is an error if both have data. The storage of a phone may keep parts of a deleted file for a while, and older backups may contain it.

### What it adds to the app

An app that never calls `Database::encrypted` contains nothing of this, and the plain `Database` goes on using the system's SQLite. One that does is larger by about 1.6 MB on iOS and 2.2 MB on an Android phone, and its first build downloads the library, 52 MB for iOS.

The license of [SQLCipher Community Edition](https://www.zetetic.net/sqlcipher/license/) wants its copyright notice and text [in the app](https://github.com/sqlcipher/SQLCipher.swift/blob/4.22.0/LICENSE.md), for example on a page about it. On Android, `androidx.sqlite` comes along, under the Apache License 2.0. The App Store asks whether an app encrypts data; with this it does.

## Elsewhere

A browser has no SQLite, so an app that is also for the web [says what happens there](modules.md#platforms-without-the-module), such as asking a server.

## In tests

`app.use_database()` lets a real SQLite in memory answer, so a test finds a misspelled column and a wrong `WHERE`. Since the next version. It needs no crate: macOS and most Linux systems have SQLite. On Windows there is none yet.

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn Notes() -> impl IntoView {
    let save = async || {
        let steps = vec![
            Sql::new("CREATE TABLE IF NOT EXISTS notes (text TEXT NOT NULL)"),
            Sql::new("INSERT INTO notes VALUES (?)").bind("Milk"),
        ];
        match Database::run("notes.db", steps).or(|| Err("There is no database here".into())).await {
            Ok(_) => alert("Saved", ""),
            Err(error) => alert("Not saved", &error),
        }
    };
    ux! { Button { on_click: move || spawn(save()), "Save" } }
}

let app = Headless::mount(Notes);
app.use_database();
app.click("Save");
assert_eq!(app.database("notes.db").read::<(i64,)>("SELECT count(*) FROM notes"), [(1,)]);

// The app is started again, with what was saved.
let again = Headless::mount(Notes);
again.use_database_of(&app);
again.fail_database("database or disk is full");
again.click("Save");
assert_eq!(again.dialogs(), ["Not saved: database or disk is full"]);
```

`app.database(file).run("INSERT …")` prepares a table, and `app.encrypted_database(file)` looks into an encrypted one, which is a plain one in a test. To say yourself what the rows are, use `app.reply_native("Database.run", …)` with a list of rows for each statement.
