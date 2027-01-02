//! Step 24: what happens where there is no such code.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{
    self,
    todos::{NewTodo, Todo},
};
use super::s12::Settings;

use super::s23::Speech;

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
