//! Steps 20 to 23: code in Swift and Kotlin, called from Rust.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{
    self,
    todos::{NewTodo, Todo},
};
use super::s12::Settings;

#[native_module(ios, android)]
pub trait Speech {
    /// Reads a todo aloud.
    fn say(text: String) -> bool;
}

#[component]
pub fn Todos() -> impl IntoView {
    let all = query(api::todos::list);
    let form = form::<NewTodo>();
    ux! {
        View {
            padding: 16,
            gap: 12,
            Form {
                form: form,
                on_submit: api::todos::add,
                on_done: |_| invalidate(api::todos::list),
                "Add"
            }
            match all.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(e) => { Text { "{e}" } }
                Load::Ready(all) => {
                    for todo in all {
                        key: todo.id,
                        Item { todo }
                    }
                }
            }
        }
    }
}

#[component]
fn Item(todo: Todo) -> impl IntoView {
    let Todo { title, .. } = todo;
    ux! {
        Row {
            padding: 12,
            align: Align::Center,
            Text { grow: 1, "{title}" }
            Button {
                on_click: move || {
                    Speech::say(title.clone())
                        .or(|| false)
                        .then(|_| {})
                },
                "Read"
            }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    ux! {
        Tabs {
            Tab {
                title: "Todos",
                icon: icons::LIST,
                Stack { title: "Todos", Todos {} }
            }
            Tab {
                title: "Settings",
                icon: icons::SETTINGS,
                Stack { title: "Settings", Settings {} }
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
