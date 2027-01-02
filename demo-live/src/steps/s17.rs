//! Step 17: a notification, three seconds later.

use uxide::notifications::Notifications;
use uxide::prelude::*;

fn remind(id: u32) {
    Notifications::ask().or(|| false).then(move |allowed| {
        if allowed {
            Notification::new(format!("todo-{id}"), "Todo", "Still open: Buy milk").after(3).show();
        }
    });
}

#[component]
pub fn App() -> impl IntoView {
    ux! { Stack { title: "Todos", Button { on_click: || remind(1), "Remind me" } } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
