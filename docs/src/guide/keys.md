# Keys and shortcuts

This page shows how to react to a real keyboard: to shortcuts such as Ctrl+S, and to every single key. Since 0.2.

An app in a browser, on a tablet or on a computer is often used with one. `shortcut` names keys that do something, and `on_key` hears every key. Both work for as long as the component that calls them is there:

```rust
use uxide::prelude::*;

#[component]
fn Mail(id: Signal<u32>) -> impl IntoView {
    let deleted = signal(false);
    shortcut("Ctrl+S", "Save", || { /* … */ });
    shortcut("Delete", "Delete this message", move || deleted.set(true));
    on_key(move |key| match key {
        Key::Down => id.update(|id| *id += 1),
        Key::Up => id.update(|id| *id = id.saturating_sub(1)),
        _ => {}
    });
    ux! {
        View {
            Text { "Message {id}" }
            if deleted.get() { Text { "Deleted" } }
        }
    }
}

let app = uxide::headless::Headless::mount(|| ux! { Mail { id: signal(1) } });
app.press_key("Down");
app.press_key("Delete");
assert_eq!(app.texts(), ["Message 2", "Deleted"]);
```

## Shortcuts

`shortcut(keys, name, run)`: the keys are a letter, a sign or a name such as `Enter`, `Escape`, `Up`, `Space` or `PageDown`, with `Ctrl+`, `Shift+` and `Alt+` before it. `Ctrl` is ⌘ on devices from Apple, also in a browser there. `shortcut_label("Ctrl+S")` gives it as the user knows it, `⌘S` or `Ctrl+S`, for a hint in the app. Since the next version.

An iPad lists the names while ⌘ is held, and Android for Meta and `/`. On a Mac those with `Ctrl` or `Alt` stand in the File menu. In a browser say in the app itself which shortcuts there are.

With `Ctrl` or `Alt`, and for `Escape`, a shortcut works also while the user writes in a field. A single letter does not: there it is a letter.

Browsers keep some for themselves, such as Ctrl+T, Ctrl+N and Ctrl+W.

## Every key

`on_key` gets a `Key`: `Key::Char('a')` for what the key writes, or a name. A key that is held down comes again and again. Keys together with Ctrl, ⌘ or Alt do not come here.

The system still does what it always does with a key, such as scrolling with the arrows. When you use a key for something else, return `true`, and it goes no further:

```rust
use uxide::prelude::*;

fn steer(turn: Signal<i32>) {
    on_key(move |key| match key {
        Key::Left => { turn.set(-1); true }
        Key::Right => { turn.set(1); true }
        _ => false,
    });
}
# let app = uxide::headless::Headless::mount(|| { steer(signal(0)); "" });
# assert!(app.press_key("Left") && !app.press_key("Up"));
```

## Who hears a key

- A pushed screen silences the screens under it in its `Stack`. A sheet or a `cover` silences everything under it. A tab that is not shown hears nothing.
- A component around the `Stack`, such as your `App`, hears keys on every screen of it: the place for shortcuts of the whole app.
- Of two shortcuts with the same keys the one that was added last wins.
- While a button has the focus, `Enter` and `Space` press it, and do not come to `on_key`.

A keyboard on the screen is for text fields only. For a game with letters draw keys of your own, and let `on_key` press them too.

On Android the first arrow after a touch only tells the system that there is a keyboard, and comes to nobody.

## In tests

`app.press_key("Ctrl+S")` presses it, in `Headless` and in [tests on a device](testing.md). A field that has the focus keeps letters to itself there too.
