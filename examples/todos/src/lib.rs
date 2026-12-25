//! An app and its server with one set of types: `api.rs` describes the
//! addresses, the screens below ask them, `server.rs` answers.

use uxide::prelude::*;

pub mod api;
pub mod server;

use api::{Todo, add_todo, set_done, todos};

#[component]
fn Item(todo: Todo) -> impl IntoView {
    let Todo { id, title, done } = todo;
    ux! {
        Row {
            padding: 12,
            align: Align::Center,
            Text { grow: 1, "{title}" }
            Button {
                on_click: async move || match set_done(id, !done).await {
                    Ok(_) => invalidate("/todos"),
                    Err(error) => alert("Not saved", &error),
                },
                text: if done { "Open again" } else { "Done" },
            }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    let open_only = signal(false);
    let title = signal(String::new());
    let all = query_endpoint(move || todos(open_only.get()));

    ux! {
        Stack {
            title: "Todos",
            ScrollView {
                padding: 16,
                gap: 12,
                TextInput { value: title, placeholder: "What is there to do?" }
                Button {
                    on_click: async move || match add_todo(title.get()).await {
                        Ok(_) => {
                            title.set(String::new());
                            invalidate("/todos");
                        }
                        Err(error) => alert("Not added", &error),
                    },
                    "Add"
                }
                Row {
                    align: Align::Center,
                    Text { grow: 1, "Only open ones" }
                    Switch { value: open_only, label: "Only open ones" }
                }
                match all.get() {
                    Load::Loading => { Spinner {} }
                    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                    Load::Ready(all) => { for todo in all { key: todo.id, Item { todo } } }
                }
            }
        }
    }
}

#[uxide::main]
fn main() {
    // `uxide run android --env API_URL=http://10.0.2.2:8790`: an emulator has a
    // network of its own.
    http::set_base_url(&env("API_URL").unwrap_or("http://127.0.0.1:8790".into()));
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::{App, server::service};

    #[test]
    fn a_todo_is_added_and_done_on_the_server() {
        let (app, server) = (Headless::mount(App), service());
        app.answer_from(&server);
        app.type_text("What is there to do?", "Buy bread");
        app.click("Add");
        app.answer_from(&server);
        assert!(app.texts().contains(&"Buy bread".to_string()));

        app.click("Done");
        app.answer_from(&server);
        app.toggle(0);
        app.answer_from(&server);
        assert!(!app.texts().contains(&"Buy bread".to_string()));
    }

    #[test]
    fn the_server_says_why_it_refuses() {
        let (app, server) = (Headless::mount(App), service());
        app.answer_from(&server);
        app.click("Add");
        app.answer_from(&server);
        assert_eq!(app.dialogs(), ["Not added: A todo needs a title"]);
    }
}
