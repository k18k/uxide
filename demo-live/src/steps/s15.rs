//! Step 15: a name from the contacts.

use uxide::contacts::Contacts;
use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{self, todos::NewTodo};
use super::s11::Item;
use super::s12::Settings;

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
                on_click: move || {
                    Contacts::pick_phone()
                        .or(|| None)
                        .then(move |picked| {
                            if let Some(picked) = picked {
                                let text = format!("Call {}", picked.name);
                                form.set(NewTodo::TITLE, text);
                            }
                        })
                },
                "Choose from contacts"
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
