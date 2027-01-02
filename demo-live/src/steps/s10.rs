//! Step 10: what others add is there by itself.

pub mod api;

use uxide::prelude::*;
use uxide::rpc::query;
use uxide::rpc::subscription;

use api::todos::{NewTodo, Todo};

#[component]
pub fn Todos() -> impl IntoView {
    let all = query(api::todos::list);
    let form = form::<NewTodo>();
    subscription(api::todos::added, |_| invalidate(api::todos::list));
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
    ux! { Text { "{title}" } }
}

#[component]
pub fn App() -> impl IntoView {
    ux! { Stack { title: "Todos", Todos {} } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
