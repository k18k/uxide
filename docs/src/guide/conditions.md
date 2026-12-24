# Conditions and lists

`if`, `if let`, `match` and `for` work inside `ux!`. When a signal they read changes, only their own children are replaced.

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
- A `for` creates all its rows again when the list changes.

These blocks can run many times. If the compiler says that a value was moved out, `clone()` it inside the block.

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
                Text { text: move || name(index.get()).to_string() }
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
