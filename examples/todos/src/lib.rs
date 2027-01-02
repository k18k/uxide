//! An app and its server in one project: the screens below call the functions in `api/`, and the
//! compiler leaves what is in them out of the app.

use uxide::prelude::*;
use uxide::rpc::{self, mutation, query, subscription};

pub mod api;

use api::todos::{AddError, Todo};

#[component]
fn Item(todo: Todo) -> impl IntoView {
    let Todo { id, owner, title, done } = todo;
    let set_done = mutation(api::todos::set_done);
    ux! {
        Row {
            padding: 12,
            align: Align::Center,
            View {
                grow: 1,
                Text { "{title}" }
                Text { color: Color::SecondaryText, "{owner}" }
            }
            Button {
                disabled: set_done.is_running(),
                on_click: move || {
                    set_done.run((id, !done)).then(|result| match result {
                        Ok(_) => invalidate(api::todos::list),
                        Err(error) => alert("Not saved", &error),
                    })
                },
                text: if done { "Open again" } else { "Done" },
            }
        }
    }
}

#[component]
fn Todos() -> impl IntoView {
    let open_only = signal(false);
    let title = signal(String::new());

    let all = query(move || api::todos::list(open_only.get()));
    let add = mutation(api::todos::add);

    // Also what this user adds on another device.
    subscription(api::todos::added, |_| invalidate(api::todos::list)).on_start(|| invalidate(api::todos::list));

    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            TextInput { value: title, placeholder: "What is there to do?" }
            Button {
                disabled: add.is_running(),
                on_click: move || {
                    add.run(title.get()).then(move |result| match result {
                        Ok(_) => {
                            title.set(String::new());
                            invalidate(api::todos::list);
                        }
                        Err(rpc::Failed::Refused(AddError::Empty)) => alert("Not added", "Give it a title"),
                        Err(rpc::Failed::Refused(AddError::TooLong { most })) => {
                            alert("Not added", &format!("A title has at most {most} letters"));
                        }
                        Err(other) => alert("Not added", &other),
                    })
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

#[component]
fn SignIn(signed_in: Signal<bool>) -> impl IntoView {
    let name = signal(String::new());
    let sign_in = mutation(api::account::sign_in);
    ux! {
        View {
            padding: 16,
            gap: 12,
            TextInput { value: name, placeholder: "Your name" }
            if let Some(error) = sign_in.error() { Text { color: Color::Danger, "{error}" } }
            Button {
                disabled: sign_in.is_running(),
                on_click: move || {
                    sign_in.run(name.get()).then(move |result| {
                        if let Ok(token) = result {
                            // Only until the app closes; `Secrets` keeps one for longer.
                            http::set_header("Authorization", Some(&format!("Bearer {token}")));
                            signed_in.set(true);
                        }
                    })
                },
                "Sign in"
            }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    let signed_in = signal(false);
    ux! {
        Stack {
            title: "Todos",
            if signed_in { Todos {} } else { SignIn { signed_in } }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    // `uxide run` starts the server too, and says where it is: see [run.env] in uxide.toml.
    http::set_base_url(&env("API_URL").unwrap_or("http://127.0.0.1:8790".into()));
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::{Headless, wait_for};

    use super::*;

    fn signed_in(server: &rpc::Service) -> Headless {
        let app = Headless::mount(App);
        app.type_text("Your name", "Ada");
        app.click("Sign in");
        app.answer_from(server);
        app
    }

    fn server() -> rpc::Service {
        api::router(api::context::App::connect().unwrap())
    }

    #[test]
    fn a_todo_is_added_and_done_on_the_server() {
        let server = server();
        let app = signed_in(&server);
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
        let server = server();
        let app = signed_in(&server);
        app.click("Add");
        app.answer_from(&server);
        app.type_text("What is there to do?", &"x".repeat(100));
        app.click("Add");
        app.answer_from(&server);
        let said = ["Not added: Give it a title", "Not added: A title has at most 80 letters"];
        assert_eq!(app.dialogs(), said);
    }

    #[test]
    fn what_is_added_on_another_device_appears_by_itself() {
        let server = server();
        let app = signed_in(&server);
        let token = app.sent_requests().last().and_then(|sent| sent.header_value("Authorization").map(str::to_string));
        let call = api::todos::add("From the phone".into()).header("Authorization", &token.unwrap());
        assert_eq!(wait_for(server.answer(call.into())).status, 200);
        app.answer_from(&server);
        assert!(app.texts().contains(&"From the phone".to_string()));
    }

    #[test]
    fn nobody_adds_a_todo_without_a_session() {
        let answer = wait_for(server().answer(api::todos::add("Buy bread".into()).into()));
        assert_eq!((answer.status, answer.text().as_str()), (401, r#"{"error":"Sign in first"}"#));
    }
}
