//! Steps 20 to 23: code in Swift and Kotlin, called from Rust.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{self, todos::Todo};
use super::s21::{Done, Screen, Task};

#[native_module(ios, android)]
pub trait Speech {
    /// Reads a todo aloud.
    fn say(text: String) -> bool;
}

#[component]
fn Item(todo: Todo, done: Done) -> impl IntoView {
    let title = todo.title.clone();
    ux! {
        Task {
            todo,
            done,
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
fn Board(todos: Signal<Vec<Todo>>) -> impl IntoView {
    let done: Done = signal(vec![1]);
    ux! {
        Screen {
            todos,
            done,
            for todo in todos.get() {
                key: todo.id,
                Item { todo, done }
            }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let all = query(api::todos::list);
    ux! {
        match all.get() {
            Load::Ready(all) => { Board { todos: signal(all) } }
            _ => { View { grow: 1 } }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
