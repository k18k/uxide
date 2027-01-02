//! Step 8: the app asks the server of step 7.

use uxide::prelude::*;
use uxide::rpc::{mutation, query};

use super::s07::api::{self, todos::Todo};

#[component]
fn Todos() -> impl IntoView {
    let title = signal(String::new());
    let all = query(api::todos::list);
    let add = mutation(api::todos::add);
    ux! {
        View {
            padding: 16,
            gap: 12,
            TextInput {
                value: title,
                placeholder: "New todo",
            }
            Button {
                on_click: move || {
                    add.run(title.get()).then(move |_| {
                        title.set(String::new());
                        invalidate(api::todos::list)
                    })
                },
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
    ux! { Text { "{title}" } }
}

#[component]
pub fn App() -> impl IntoView {
    ux! { Stack { title: "Todos", Todos {} } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
