//! Step 18: a database on the phone.

use uxide::database::{Database, Sql};
use uxide::prelude::*;

const FILE: &str = "todos.db";

fn add_todo(title: String, todos: Signal<Vec<(i64, String)>>) {
    let steps =
        vec![Sql::new("INSERT INTO todos (title) VALUES (?)").bind(title), Sql::new("SELECT id, title FROM todos")];
    Database::run(FILE, steps).or(|| Err("No database here.".into())).then(move |answer| {
        match answer.and_then(|a| a[1].read()) {
            Ok(rows) => todos.set(rows),
            Err(e) => alert("Not saved", &e),
        }
    });
}

#[component]
pub fn App() -> impl IntoView {
    let title = signal(String::new());
    let todos = signal(Vec::<(i64, String)>::new());
    let table = "CREATE TABLE IF NOT EXISTS todos (id INTEGER PRIMARY KEY, title TEXT)";
    Database::run(FILE, vec![Sql::new(table)]).or(|| Ok(vec![])).run();
    ux! {
        Stack {
            title: "Todos",
            View {
                padding: 16,
                gap: 12,
                TextInput { value: title, placeholder: "New todo" }
                Button {
                    on_click: move || {
                        add_todo(title.get(), todos);
                        title.set(String::new());
                    },
                    "Add"
                }
                for (_, title) in todos.get() {
                    Text { "{title}" }
                }
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
