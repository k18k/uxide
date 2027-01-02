//! Step 4: one value more.

use uxide::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    let todos = signal(Vec::<String>::new());
    let left = memo(move || todos.get().len());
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
                Text { "{left} to do" }
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}

// Step 6.
#[cfg(test)]
mod tests {
    use super::*;
    use uxide::headless::Headless;

    #[test]
    fn adds_a_todo() {
        let app = Headless::mount(App);
        app.type_text("New todo", "Buy milk");
        app.click("Add");
        assert_eq!(app.texts(), ["Buy milk", "1 to do"],);
    }
}
