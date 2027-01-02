//! Step 14: a code in place of typing.

use uxide::FormOf;
use uxide::prelude::*;
use uxide::rpc::query;
use uxide::scanning::Scanner;

use super::s10::api::{self, todos::NewTodo};
use super::s11::Item;
use super::s12::Settings;

async fn scan(form: FormOf<NewTodo>) {
    match Scanner::scan("Point at a code").await {
        Ok(Some(code)) => form.set(NewTodo::TITLE, code.text),
        Ok(None) => {} // the user closed it
        Err(reason) => alert("No scanner", &reason),
    }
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
            Button {
                on_click: move || spawn(scan(form)),
                "Scan"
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
