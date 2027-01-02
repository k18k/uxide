//! Step 26: what happens where there is no such code.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{self, todos::Todo};
use super::s21::{Done, Screen, Task};

use super::s25::Speech;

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
                        .otherwise({
                            let text = title.clone();
                            move || alert("Todo", &text)
                        })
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
