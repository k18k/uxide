# Phones and computers

This page shows how one app gets a layout for phones and another for tablets and computers. Often that is tabs at the bottom of a phone, and a sidebar on the left of a computer. The components, the state and the logic stay the same.

## Tabs move by themselves

`Tabs` is a bar at the bottom of a phone and a sidebar where there is room for it. You write it once, and everything stays in place when the window changes its size: the selected tab, open screens, what was typed.

On an iPad the system decides between its own sidebar and a bar at the top.

## Areas that the user makes larger

`Split` puts two areas beside each other with a line that can be dragged. Since the next version.

```rust
use uxide::prelude::*;

#[component]
fn Mail() -> impl IntoView {
    let list_width = signal(280.0);
    ux! {
        Split {
            size: list_width,
            min: 200,
            max: 480,
            grow: 1,
            View { Text { "All mail" } }
            View { Text { "One message" } }
        }
    }
}
# assert_eq!(uxide::headless::Headless::mount(Mail).texts(), ["All mail", "One message"]);
```

`vertical: true` puts them above each other. A `Split` can stand in another one. On a phone there is no room for it: show one area at a time there, with `wide()`.

## `wide()`

`wide()` tells whether there is room for a sidebar: `true` on a computer or a tablet, `false` on a phone, also when it is held sideways. It is reactive, so an `if` follows the window.

Use it inside a screen to add or move a part:

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn Messages() -> impl IntoView {
    ux! {
        Row {
            View { grow: 1, Text { "Messages" } }
            if wide() {
                View { width: 320, Text { "Details" } }
            }
        }
    }
}

let app = Headless::mount(Messages);
assert_eq!(app.texts(), ["Messages"]);
app.resize(1280, 800);
assert_eq!(app.texts(), ["Messages", "Details"]);
```

## Two whole layouts

When the two have little in common, choose between them at the root. Here the phone gets `Tabs` and the computer a sidebar of your own:

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    // Above the choice, so both layouts share it.
    let page = signal(0_usize);

    ux! {
        if wide() {
            Row {
                View {
                    width: 260,
                    padding: 20,
                    gap: 8,
                    background: Color::Surface,
                    Text { font_size: 22, bold: true, "My company" }
                    Button { on_click: move || page.set(0), "Inbox" }
                    Button { on_click: move || page.set(1), "Saved" }
                }
                match page.get() {
                    0 => { Stack { title: "Inbox", Inbox {} } }
                    _ => { Stack { title: "Saved", Saved {} } }
                }
            }
        } else {
            Tabs {
                selected: page,
                Tab { title: "Inbox", icon: icons::MAIL, Stack { title: "Inbox", Inbox {} } }
                Tab { title: "Saved", icon: icons::HEART, Stack { title: "Saved", Saved {} } }
            }
        }
    }
}

#[component]
fn Inbox() -> impl IntoView {
    ux! { Text { "Your messages" } }
}

#[component]
fn Saved() -> impl IntoView {
    ux! { Text { "Your saved messages" } }
}

let app = Headless::mount(App);
app.resize(1280, 800);
app.click("Saved");
assert_eq!(app.texts(), ["My company", "Your saved messages"]);
app.resize(390, 844);
assert_eq!(app.tabs(), ["Inbox", "Saved"]);
```

- When the window crosses the line, one layout is removed and the other is built. State created **above** the `if` survives, such as `page` here, and so do [queries](data.md), [context](state.md#sharing-state) and storage. State created inside a layout, and screens opened with `push`, do not.
- `selected` ties the tab on screen to a signal, in both directions.
- In the wide layout `push` goes to the `Stack` beside the sidebar.

## Your own limits

`window_size()` returns the width and the height in points. `wide()` means at least 768 by 480. For another limit, compute it once with `memo`, so that the layout changes only when the answer does:

```rust
use uxide::prelude::*;

#[component]
fn Columns() -> impl IntoView {
    let three = memo(|| window_size().width >= 1200.0);
    ux! { Text { text: move || if three.get() { "Three columns" } else { "One column" } } }
}
# let app = uxide::headless::Headless::mount(Columns);
# assert_eq!(app.texts(), ["One column"]);
# app.resize(1300, 800);
# assert_eq!(app.texts(), ["Three columns"]);
```

## On the web

An app fills the window. To keep an app made for phones in a centered column, set `max_width` in [`uxide.toml`](../reference/config.md):

```toml
[web]
max_width = 640
```

`wide()` and `window_size()` go by the width the app gets, not by the browser's window. Where `wide()` is true, a `sheet` is a panel in the middle of the screen.
