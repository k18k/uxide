//! Step 18: a message of a server, which a function of the app looks at first. A tap opens the todo.

use uxide::notifications::{PushMessage, Wake};
use uxide::prelude::*;

use super::s12;

#[derive(Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/todos/{id}")]
    Todo { id: u32 },
}

// Runs while the app is closed, too.
#[uxide::wake]
pub fn wake() {
    Notifications::on_wake(arrived);
}

async fn arrived(message: PushMessage) -> Wake {
    let id = &message.data["todo"];
    Wake::Show(Notification::new(format!("todo-{id}"), "Ada shared a todo", message.title).link(format!("/todos/{id}")))
}

#[component]
pub fn App() -> impl IntoView {
    // From Apple or from Google: your server sends with it.
    Notifications::on_token(|token| {
        Request::post("/devices").json(&token).send(|_| {});
    });
    routes(
        || Page::Home,
        |page| match page {
            Page::Home => {}
            Page::Todo { id } => push("Todo", move || {
                ux! {
                    Shared { id }
                }
            }),
        },
    );
    s12::show()
}

#[component]
fn Shared(id: u32) -> impl IntoView {
    ux! {
        View {
            padding: 16,
            gap: 8,
            Text { font_size: 22, bold: true, "Water plants" }
            Text { color: Color::SecondaryText, "Todo {id}, shared by Ada" }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
