use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Item {
    id: u32,
    name: String,
    done: bool,
}

#[component]
fn ItemRow(item: Item, items: Signal<Vec<Item>>) -> impl IntoView {
    let Item { id, name, done } = item;
    let toggle = move || {
        items.update(|items| {
            for item in items.iter_mut().filter(|item| item.id == id) {
                item.done = !item.done;
            }
        });
    };
    ux! {
        Row {
            on_click: toggle,
            padding: 12,
            gap: 12,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 12,
            Text { grow: 1, color: if done { Color::SecondaryText } else { Color::Text }, "{name}" }
            if done { Icon { path: icons::CHECK, label: "In the basket" } }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    let items = signal(storage::get_json::<Vec<Item>>("items").unwrap_or_default());
    effect(move || items.with(|items| storage::set_json("items", items)));
    let draft = signal(String::new());
    let left = memo(move || items.with(|items| items.iter().filter(|item| !item.done).count()));

    let add = move || {
        let name = draft.get().trim().to_string();
        if name.is_empty() {
            return;
        }
        items.update(|items| {
            let id = items.iter().map(|item| item.id).max().unwrap_or(0) + 1;
            items.push(Item { id, name, done: false });
        });
        draft.set(String::new());
    };

    ux! {
        Stack {
            title: "Shopping",
            ScrollView {
                padding: 16,
                gap: 12,
                TextInput { value: draft, placeholder: "What do you need?", on_submit: add }
                Button { on_click: add, "Add" }
                Text { color: Color::SecondaryText, "{left} left to buy" }
                for item in items.get() {
                    key: item.id,
                    ItemRow { item, items }
                }
                if items.with(|items| items.iter().any(|item| item.done)) {
                    Button {
                        on_click: async move || {
                            let remove = Dialog::new("Remove what is in the basket?").action("Remove").destructive();
                            if remove.await {
                                items.update(|items| items.retain(|item| !item.done));
                            }
                        },
                        "Clear"
                    }
                }
            }
        }
    }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn a_tap_puts_an_item_in_the_basket(app: Driver) {
        for name in ["Milk", "Bread"] {
            app.type_into("What do you need?", name).await;
            app.tap("Add").await;
        }
        app.see("2 left to buy").await;
        app.tap("Milk").await;
        app.see("1 left to buy").await;
    }
}

#[cfg(test)]
mod storage_tests {
    use uxide::headless::Headless;

    use super::App;

    #[test]
    fn the_list_is_kept() {
        let app = Headless::mount(App);
        app.type_text("What do you need?", "Milk");
        app.click("Add");
        assert_eq!(app.stored("items").as_deref(), Some(r#"[{"id":1,"name":"Milk","done":false}]"#));
    }
}
