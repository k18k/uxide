//! Step 2, which step 3 runs.

use uxide::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    let todos = signal(Vec::<String>::new());
    let title = signal(String::new());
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
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
