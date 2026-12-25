//! The app of the tutorial: https://k18k.github.io/uxide/tutorial/index.html

use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Item {
    id: u32,
    name: String,
    #[serde(default)]
    note: String,
    done: bool,
}

/// The list, and everything that can be done with it. Every screen gets it with
/// `use_context`.
#[derive(Clone, Copy)]
struct Shopping {
    items: Signal<Vec<Item>>,
}

impl Shopping {
    fn load() -> Self {
        let items = signal(storage::get_json::<Vec<Item>>("items").unwrap_or_default());
        effect(move || items.with(|items| storage::set_json("items", items)));
        Shopping { items }
    }

    fn add(self, name: &str) {
        self.items.update(|items| {
            let id = items.iter().map(|item| item.id).max().unwrap_or(0) + 1;
            items.push(Item { id, name: name.to_string(), note: String::new(), done: false });
        });
    }

    fn change(self, id: u32, change: impl Fn(&mut Item)) {
        self.items.update(|items| items.iter_mut().filter(|item| item.id == id).for_each(change));
    }

    fn remove(self, unwanted: impl Fn(&Item) -> bool) {
        self.items.update(|items| items.retain(|item| !unwanted(item)));
    }
}

#[component]
fn ItemRow(item: Item) -> impl IntoView {
    let shopping = use_context::<Shopping>();
    let Item { id, name, note, done } = item.clone();
    let has_note = !note.is_empty();
    ux! {
        Row {
            on_click: move || shopping.change(id, |item| item.done = !item.done),
            padding: 12,
            gap: 12,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 12,
            View {
                grow: 1,
                Text { color: if done { Color::SecondaryText } else { Color::Text }, "{name}" }
                if has_note { Text { font_size: 14, color: Color::SecondaryText, "{note}" } }
            }
            if done { Icon { path: icons::CHECK, label: "In the basket" } }
            View {
                label: format!("About {name}"),
                on_click: move || {
                    let item = item.clone();
                    push(item.name.clone(), move || ux! { Details { item } });
                },
                Icon { path: icons::CHEVRON_RIGHT, color: Color::SecondaryText }
            }
        }
    }
}

#[component]
fn Details(item: Item) -> impl IntoView {
    let shopping = use_context::<Shopping>();
    let id = item.id;
    let note = signal(item.note);
    effect(move || {
        let note = note.get();
        shopping.change(id, |item| item.note = note.clone());
    });
    ux! {
        View {
            padding: 16,
            gap: 12,
            TextInput { value: note, placeholder: "Note", multiline: true }
            Button {
                on_click: move || {
                    shopping.remove(|item| item.id == id);
                    pop();
                },
                "Remove from the list"
            }
        }
    }
}

#[component]
fn ShoppingList() -> impl IntoView {
    let shopping = use_context::<Shopping>();
    let items = shopping.items;
    let draft = signal(String::new());
    let left = memo(move || items.with(|items| items.iter().filter(|item| !item.done).count()));

    let add = move || {
        let name = draft.get().trim().to_string();
        if !name.is_empty() {
            shopping.add(&name);
            draft.set(String::new());
        }
    };

    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            Row {
                gap: 12,
                align: Align::Center,
                TextInput { grow: 1, value: draft, placeholder: "What do you need?", on_submit: add }
                View {
                    label: "Add",
                    on_click: add,
                    padding: 8,
                    background: Color::Accent,
                    corner_radius: 20,
                    Icon { path: icons::PLUS, color: Color::OnAccent }
                }
            }
            if left.get() == 0 {
                View {
                    padding: 32,
                    gap: 8,
                    align: Align::Center,
                    Icon { path: icons::HEART, size: 40, color: Color::Accent }
                    Text { color: Color::SecondaryText, "Nothing left to buy" }
                }
            } else {
                Text { color: Color::SecondaryText, "{left} left to buy" }
            }
            View {
                gap: 8,
                animate_layout: 250,
                for item in items.get() {
                    key: item.id,
                    ItemRow { item }
                }
            }
            if items.with(|items| items.iter().any(|item| item.done)) {
                Button {
                    on_click: async move || {
                        let remove = Dialog::new("Remove what is in the basket?").action("Remove").destructive();
                        if remove.await {
                            shopping.remove(|item| item.done);
                        }
                    },
                    "Clear"
                }
            }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    provide_context(Shopping::load());
    set_theme(Theme::new().color(Color::Accent, 0x15803D, 0x4ADE80).color(Color::OnAccent, 0xFFFFFF, 0x052E16).color(
        Color::Surface,
        0xF0FDF4,
        0x14231A,
    ));
    ux! { Stack { title: "Shopping", ShoppingList {} } }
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

    async fn an_item_has_a_note_on_its_own_screen(app: Driver) {
        app.type_into("What do you need?", "Milk").await;
        app.tap("Add").await;
        app.tap("About Milk").await;
        app.type_into("Note", "Two bottles").await;
        app.back().await;
        app.see("Two bottles").await;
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
        assert!(app.tap("Add"));
        assert_eq!(app.stored("items").as_deref(), Some(r#"[{"id":1,"name":"Milk","note":"","done":false}]"#));
    }
}
