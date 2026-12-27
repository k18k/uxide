# Finding mistakes

This page helps to find a mistake: with the inspector of the running app, and with what the messages of Uxide mean.

## The inspector on your computer

A wrong text on the screen? `--inspect` leads to the signal behind it. Since 0.1.2.

```bash
uxide run ios --watch --inspect       # or android, web
```

A page opens in your browser and follows the running app:

- **Point at an element in the app**, then touch the text. The page shows its component, the file and line that create it, and the signals it follows. The other way round, a click in the tree marks the element in the app.
- **Signals** have their values, where they were created and how often they changed.
- **Changes** say what has happened and why: `on_click, src/form.rs:40 → Button, src/form.rs:42` below the name of the signal. "Outside of a handler" is what the user types, a timer or the answer of a server. `async` handlers are named also after an `await`.

Only debug builds know all this. Nothing leaves your computer.

## The inspector in the app

Without a computer nearby, the same is a sheet in a debug build of the app: the signals, the last changes, and a button to point at an element. Since 0.1.2: the changes and the button.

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

In a test, `uxide::inspect::signals()`, `elements()` and `changes()` return the same.

## Messages while the app runs

A panic in a handler shows its message with the file and the line, and the app goes on (in a browser it stops). "A signal was read after the screen that created it was removed" names the line that read it: create the signal further up, or check `is_alive()`.

## Messages from the compiler

| It says | Do this |
|---|---|
| ``this property takes `String`, not `{integer}` ``, ``expected `String`, found integer`` | Use `"{number}"`, or `number.to_string()` |
| ``the trait bound `u32: From<i32>` is not satisfied`` | Write the number with the type of the property: `7u32` |
| `use of moved value`, `borrow of moved value` | `clone()` the value before the closure that uses it, or keep it in [`stored`](conditions.md) |
| ``an `if` needs a `bool` or a `Signal<bool>` `` | Compare it, or use `if let` for an `Option` |
| ``missing field `size` in initializer of `Card` ``, `function is expected to take 0 arguments` | The component has properties that are not set |
| ``no method named `margin` found for struct `uxide::View` `` | The element has [no such property](../reference/elements.md) |
| `does not work on the platform this is compiled for` | Add a [fallback](modules.md#platforms-without-the-module) |
