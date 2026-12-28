# Conditions and lists

This page shows how to show something only sometimes, and how to show lists of any length. `if`, `if let`, `match` and `for` work inside `ux!`. When a signal they read changes, only their own children are replaced.

```rust
use uxide::prelude::*;

#[component]
fn Tasks() -> impl IntoView {
    let tasks = signal(vec!["Water the plants".to_string()]);

    ux! {
        View {
            gap: 8,
            if tasks.with(Vec::is_empty) {
                Text { "All done" }
            } else {
                Button { on_click: move || tasks.set(Vec::new()), "Clear" }
            }
            for task in tasks.get() {
                Text { "{task}" }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(Tasks);
assert_eq!(app.texts(), ["Water the plants"]);
app.click("Clear");
assert_eq!(app.texts(), ["All done"]);
```

- An `if` replaces its children when the condition flips, not every time a signal in it changes.
- A `match` or `if let` does so when the value is different. The value needs `Clone` and `PartialEq`.
- A `for` creates all its rows again when the list changes, unless its rows have a [key](#keys).
- A `Signal<bool>` is a condition by itself: `if open { … }`. A case with one element needs no braces: `1 => Text { "one" },`.

These blocks can run many times, and each is a closure of its own. If the compiler says that a value was moved out, `clone()` it inside the block. When two blocks or handlers need the same value, make it `Copy` with `stored`, as signals are. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Details(lines: Vec<String>) -> impl IntoView {
    let lines = stored(lines);
    ux! {
        View {
            if lines.with(Vec::is_empty) { Text { "Nothing" } }
            for line in lines.get() { Text { "{line}" } }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Details { lines: vec!["One".to_string()] } });
# assert_eq!(app.texts(), ["One"]);
```

`stored` is for what does not change: data from a server, a client, a sender. What changes is a signal.

## Keys

Give the rows of a `for` a `key` when they hold something the user would lose, such as a text field:

```rust
use uxide::prelude::*;

#[component]
fn People() -> impl IntoView {
    let people = signal(vec![(1, "Ada"), (2, "Bob")]);
    ux! {
        View {
            for (id, name) in people.get() {
                key: id,
                Person { name }
            }
            Button { on_click: move || people.update(|people| people.insert(0, (3, "Cy"))), "Add" }
        }
    }
}

#[component]
fn Person(name: String) -> impl IntoView {
    let note = signal(String::new());
    ux! { TextInput { value: note, placeholder: format!("About {name}") } }
}
# let app = uxide::headless::Headless::mount(People);
# app.click("Add");
# assert!(app.type_text("About Cy", "new"));
```

Rows whose item is the same stay as they are and only move. An item that is different under the same key gets a new row. The items need `Clone` and `PartialEq`.

**A row that edits its own item** would so lose the cursor with every letter. Loop over the ids alone there, and let the row look up what belongs to its id. [Lists are a `for` with a key](differences.md#lists-are-a-for-with-a-key) has the wrong and the right form in full.

## Long lists

Use `for` for a handful of rows and `List` for anything longer. `List` creates only the rows that fit on the screen and reuses them while scrolling, so its cost does not grow with the number of items.

A row is built once and shows many items during its life. That is why it gets a *signal* with the index to show:

```rust
use uxide::prelude::*;

#[component]
fn Cities() -> impl IntoView {
    let cities = signal(vec!["Warsaw", "Oslo", "Lisbon", "Cairo"]);
    let name = move |index: usize| cities.with(|all| all.get(index).copied().unwrap_or_default());

    ux! {
        List {
            count: move || cities.with(Vec::len),
            row: move |index: Signal<usize>| ux! {
                Text { text: move || name(index.get()) }
            },
            on_select: move |index: usize| alert("You chose", name(index)),
        }
    }
}

let app = uxide::headless::Headless::mount(Cities);
assert!(app.select_row(1));
assert_eq!(app.dialogs(), ["You chose: Oslo"]);
```

A list scrolls by itself and takes the height its parent has left, so do not put it in a `ScrollView`.

### Side by side

With `columns` the items stand beside each other, as photos, products and notes often do. `count`, `row` and `on_select` still speak of single items. Since 0.2.

```rust
use uxide::prelude::*;

#[component]
fn Album(photos: Signal<Vec<String>>) -> impl IntoView {
    ux! {
        List {
            columns: move || if wide() { 4 } else { 2 },
            gap: 12,
            count: move || photos.with(Vec::len),
            row: move |index: Signal<usize>| ux! {
                View {
                    grow: 1, padding: 12, corner_radius: 12, background: Color::Surface,
                    Text { text: move || photos.with(|all| all.get(index.get()).cloned().unwrap_or_default()) }
                }
            },
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Album { photos: signal(vec!["Sea".into(), "Hills".into(), "Town".into()]) } });
# assert_eq!(app.texts(), ["Sea", "Hills", "Town"]);
```

`grow: 1` makes the items of one line equally high. `on_swipe` and `on_move` work without `columns` only.
