//! Step 5: the list is still there after a new start.

use uxide::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    let saved = storage::get_json::<Vec<String>>("todos");
    let todos = signal(saved.unwrap_or_default());
    effect(move || storage::set_json("todos", &todos.get()));
    let title = signal(String::new());
    let left = memo(move || todos.get().len());
    let add = move || {
        todos.update(|t| t.push(title.get()));
        title.set(String::new());
    };
    ux! {
        Stack {
            title: "Todos",
            View {
                padding: 16,
                gap: 12,
                TextInput {
                    value: title,
                    placeholder: "New todo",
                }
                Button { on_click: add, "Add" }
                for todo in todos.get() {
                    Text { "{todo}" }
                }
                Text { "{left} to do" }
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
