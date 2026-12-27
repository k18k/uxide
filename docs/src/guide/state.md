# State

This page explains signals, which hold the state of an app, and what follows them: properties, computed values and effects.

## Signals

A signal holds a value and knows who uses it.

```rust
use uxide::prelude::*;

let count = signal(0);

count.set(5);                  // replace the value
count.update(|n| *n += 1);     // change it in place
assert_eq!(count.get(), 6);    // read a copy

let names = signal(vec!["Ada", "Grace"]);
assert_eq!(names.with(Vec::len), 2); // read without copying
```

Whatever reads a signal while it computes, such as a text, a reactive property or an effect, runs again when the signal changes. `get_untracked` reads without that connection.

Signals are `Copy`: closures capture them with `move` and no `clone()`.

## Properties that change

A property that can change takes a value, a closure that returns one, or a signal. The last two keep it up to date. Since 0.1.2; before, only a closure written in place did.

```rust
use uxide::prelude::*;

#[component]
fn Profile(name: Signal<String>) -> impl IntoView {
    let initial = move || name.get().chars().next().unwrap_or('?').to_string();
    ux! {
        View {
            Text { text: initial }                                     // a closure in a variable
            Text { text: name }                                        // a signal
            Text { text: move || format!("Hello, {}", name.get()) }    // a closure in place
            Text { "Hello, {name}" }                                   // the short way for texts
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Profile { name: signal("Ada".to_string()) } });
# assert_eq!(app.texts(), ["A", "Ada", "Hello, Ada", "Hello, Ada"]);
```

A component of your own can take all of that too, with a parameter of the type `Prop<String>`. It gets a closure as `Prop::Dynamic(Rc::new(…))`; for most components a `Signal` as parameter is enough.

## Computed values

`memo` computes a value from signals. Its readers run again only when the result is different.

```rust
use uxide::prelude::*;

let price = signal(20);
let count = signal(2);
let total = memo(move || price.get() * count.get());

count.set(3);
assert_eq!(total.get(), 60);
```

## Effects

`effect` runs a function now and again whenever a signal it read changes. Use it to do something outside the UI, such as saving. For computing values use `memo`.

```rust
use uxide::prelude::*;

#[component]
fn Notes() -> impl IntoView {
    let note = signal(storage::get("note").unwrap_or_default());
    effect(move || storage::set("note", &note.get()));

    ux! { TextInput { value: note, placeholder: "Note", multiline: true } }
}

let app = uxide::headless::Headless::mount(Notes);
app.type_text("Note", "Buy milk");
assert_eq!(app.stored("note").as_deref(), Some("Buy milk"));
```

## Several changes at once

Each `set` updates its readers at once. `batch` groups changes, so the readers run once:

```rust
use uxide::prelude::*;

let first = signal("Ada");
let last = signal("Lovelace");

batch(|| {
    first.set("Grace");
    last.set("Hopper");
});
```

## Sharing state

To hand a value to everything below a component, without passing it through every level, provide it as context. It is found by its type.

```rust
use uxide::prelude::*;

#[derive(Clone)]
struct Session {
    user: Signal<String>,
}

#[component]
fn App() -> impl IntoView {
    provide_context(Session { user: signal("Ada".to_string()) });
    ux! { View { Profile {} } }
}

#[component]
fn Profile() -> impl IntoView {
    let user = use_context::<Session>().user;
    ux! { Text { "Signed in as {user}" } }
}

let app = uxide::headless::Headless::mount(App);
assert_eq!(app.texts(), ["Signed in as Ada"]);
```

Context also reaches pushed screens, sheets, list rows and handlers. `use_context` panics when nobody provided the type; `try_use_context` returns an `Option`.

What a context holds has to be cloned for every handler, unless all of it is `Copy`. Signals are; put anything else, such as a client, in [`stored`](conditions.md), and derive `Clone, Copy` for the struct.

## How long state lives

A signal belongs to the screen, or the branch of an `if`, that created it, and goes away with it. Timers and effects end at the same moment, and an answer from the server that arrives too late is ignored.
