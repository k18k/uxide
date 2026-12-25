# A database on the phone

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
- Columns hold whole numbers, fractions, texts and [`Bytes`](https://docs.rs/uxide/latest/uxide/struct.Bytes.html): `.bind(Bytes(data))`, and `read::<(i64, Bytes)>()`. A `bool` is stored as 0 or 1. Large pictures are better kept as files.
- Calls run one after another, away from the main thread, so the app does not stutter.

## When the tables change

List every statement that ever changed the tables, and let `migrate` run those that this phone has not run yet. It counts them in SQLite's own `user_version`.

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

## Elsewhere

A browser has no SQLite, so an app that is also for the web [says what happens there](modules.md#platforms-without-the-module), such as asking a server.

> The file is not encrypted beyond what the phone does for all apps. Encrypt sensitive values yourself and keep the key in [`Secrets`](files.md#secrets).

In a test, `app.reply_native("Database.run", …)` gives the rows: a list with one list of rows for each statement.
