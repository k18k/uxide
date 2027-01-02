use uxide::prelude::*;

#[derive(Clone, PartialEq)]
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
        })
    };

    ux! {
        Row {
            padding: 16,
            gap: 12,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 12,
            on_click: toggle,
            Text {
                grow: 1,
                color: if done {
                    Color::SecondaryText
                } else {
                    Color::Text
                },
                "{name}"
            }
            if done { Icon { path: icons::CHECK, label: "In the basket" } }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    let name = signal(String::new());
    let next = signal(3);
    let items = signal(vec![
        Item {
            id: 1,
            name: "Milk".into(),
            done: false,
        },
        Item {
            id: 2,
            name: "Bread".into(),
            done: true,
        },
    ]);
    let left = memo(move || items.get().iter().filter(|item| !item.done).count());
    let add = move || {
        if name.get().trim().is_empty() {
            return;
        }
        items.update(|items| {
            items.push(Item {
                id: next.get(),
                name: name.get(),
                done: false,
            })
        });
        next.update(|next| *next += 1);
        name.set(String::new());
    };

    ux! {
        Stack {
            title: "Shopping",
            ScrollView {
                padding: 16,
                gap: 12,
                Text { color: Color::SecondaryText, "{left} left" }
                for item in items.get() {
                    key: item.id,
                    ItemRow { item, items }
                }
                TextInput { value: name, placeholder: "What else?", on_submit: add }
                Button { on_click: add, "Add" }
            }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
