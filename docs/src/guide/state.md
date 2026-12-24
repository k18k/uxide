# State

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

## How long state lives

A signal belongs to the screen, or the branch of an `if`, that created it, and goes away with it. Timers and effects end at the same moment, and an answer from the server that arrives too late is ignored.
