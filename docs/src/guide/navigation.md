# Screens

## Tabs and stacks

`Stack` is a stack of screens with a title bar and a back button. `Tabs` is a bar of tabs, or a [sidebar where there is room](wide.md). One of them is usually the root of the app, and a `Tab` often holds a `Stack`:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let unread = signal(2);

    ux! {
        Tabs {
            Tab {
                title: "Home",
                icon: icons::HOME,
                Stack { title: "Home", Home {} }
            }
            Tab {
                title: "Messages",
                icon: icons::MAIL,
                badge: move || if unread.get() > 0 { unread.get().to_string() } else { String::new() },
                Stack { title: "Messages", Text { "{unread} unread" } }
            }
        }
    }
}

#[component]
fn Home() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            Button { on_click: || push("Details", || ux! { Details { id: 7u32 } }), "Open" }
        }
    }
}

#[component]
fn Details(id: u32) -> impl IntoView {
    ux! {
        View {
            Text { "Number {id}" }
            Button { on_click: pop, "Back to the list" }
        }
    }
}

let app = uxide::headless::Headless::mount(App);
assert_eq!(app.tabs(), ["Home", "Messages"]);
assert_eq!(app.tab_badges(), ["", "2"]);
app.click("Open");
assert_eq!(app.pushed_titles(), ["Details"]);
```

| | |
|---|---|
| `push("Title", \|\| ux! { … })` | Opens a screen on top, with a back button |
| `pop()` | Goes back one screen |
| `replace("Title", \|\| ux! { … })` | Replaces the whole stack, with no way back; for moving from sign-in to the app |

`hide_header: true` on a `Stack` removes the title bar, for screens that draw their own.

## Sheets and dialogs

A sheet slides up over the screen. It is as tall as its content and closes when swiped down or with `dismiss()`.

```rust
use uxide::prelude::*;

#[component]
fn Options() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            Text { "Options" }
            Button { on_click: dismiss, "Done" }
        }
    }
}

#[component]
fn Screen() -> impl IntoView {
    ux! {
        View {
            Button { on_click: || sheet(Options), "Options" }
            Button {
                on_click: || confirm("Delete?", "This cannot be undone.", || alert("Deleted", "It is gone.")),
                "Delete"
            }
        }
    }
}

let app = uxide::headless::Headless::mount(Screen);
app.click("Delete");
assert_eq!(app.dialogs(), ["Delete?: This cannot be undone."]);
```

Addresses for screens, deep links and the browser's back button do not exist yet.
