use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let items = signal(Vec::<String>::new());
    let draft = signal(String::new());

    let add = move || {
        let name = draft.get();
        if !name.trim().is_empty() {
            items.update(|items| items.push(name.trim().to_string()));
            draft.set(String::new());
        }
    };

    ux! {
        Stack {
            title: "Shopping",
            ScrollView {
                padding: 16,
                gap: 12,
                TextInput { value: draft, placeholder: "What do you need?", on_submit: add }
                Button { on_click: add, "Add" }
                if items.with(Vec::is_empty) {
                    Text { color: Color::SecondaryText, "Your list is empty." }
                }
                for name in items.get() {
                    Text { "{name}" }
                }
            }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn what_was_typed_is_on_the_list(app: Driver) {
        app.see("Your list is empty.").await;
        app.type_into("What do you need?", "Milk").await;
        app.tap("Add").await;
        app.see("Milk").await;
        app.see_no("Your list is empty.").await;
    }
}
