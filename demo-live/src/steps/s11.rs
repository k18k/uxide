//! Step 11: a second screen.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{
    self,
    todos::{NewTodo, Todo},
};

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
pub fn Item(todo: Todo) -> impl IntoView {
    let Todo { id, title, .. } = todo;
    ux! {
        Row {
            padding: 12,
            align: Align::Center,
            Text { grow: 1, "{title}" }
            Button {
                on_click: move || {
                    push("Todo", move || ux! {
                        Detail { id }
                    })
                },
                "Open"
            }
        }
    }
}

#[component]
fn Detail(id: u32) -> impl IntoView {
    ux! { View { padding: 16, Text { "Todo {id}" } } }
}

#[component]
pub fn App() -> impl IntoView {
    ux! { Stack { title: "Todos", Todos {} } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
