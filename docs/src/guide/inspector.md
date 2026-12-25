# Finding mistakes

## The inspector

In a debug build the inspector lists the signals of your components: their values, where they were created, how often they changed and how many places follow them.

```rust
use uxide::prelude::*;

#[component]
fn Counter() -> impl IntoView {
    let count = signal(0);
    ux! {
        View {
            Text { "{count}" }
            Button { on_click: move || count.update(|n| *n += 1), "Add" }
            if cfg!(debug_assertions) { Button { on_click: open_inspector, "Inspector" } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Counter);
# app.click("Add");
# app.click("Inspector");
# assert!(app.texts().contains(&"count = 1".to_string()));
```

It opens as a sheet and keeps itself up to date. It knows every signal written as `let name = signal(...)` or `memo(...)` in a `#[component]`. In a release build there are no names and the sheet does not open.

What to look for:

- **A value that changed, but 0 readers:** something reads it outside of `ux!`, an effect or a closure, so it does not follow changes.
- **Many changes for one tap:** two effects may be setting each other. Group them with [`batch`](state.md), or compute one from the other with `memo`.

In a test, `uxide::inspect::signals()` returns the same list.

## Messages while the app runs

A panic in a handler shows its message with the file and the line, and the app goes on (in a browser it stops). "A signal was read after the screen that created it was removed" names the line that read it: create the signal further up, or check `is_alive()`.

## Messages from the compiler

| It says | Do this |
|---|---|
| `expected \`String\`, found integer` | Use `"{number}"`, or `number.to_string()` |
| `borrow of moved value` | `clone()` the value before the closure that uses it |
| `an \`if\` needs a \`bool\` or a \`Signal<bool>\`` | Compare it, or use `if let` for an `Option` |
| `function is expected to take 0 arguments` | The component has properties that are not set |
| `does not work on the platform this is compiled for` | Add a [fallback](modules.md#platforms-without-the-module) |
