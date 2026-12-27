# Screens

This page shows how to move between screens: with tabs and stacks, sheets and dialogs, and with addresses for links and the browser.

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
| `pop_to_root()` | Goes back to the first screen, for example after deleting what the others showed. Since 0.1.1. |
| `replace("Title", \|\| ux! { … })` | Replaces the whole stack, with no way back; for moving from sign-in to the app |
| `on_return(\|\| …)` | Runs when the user comes back to the screen it is called on, from a screen or a sheet opened there. Since 0.1.2. |

Load again what may have changed meanwhile with `on_return(move || orders.refetch())` in the component of the screen. It does not run when the screen appears for the first time.

## The title bar

The title of a `Stack` can follow signals, and buttons go beside it. A pushed screen sets its own from the inside. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Rooms(name: Signal<String>, unread: Signal<u32>) -> impl IntoView {
    ux! {
        Stack {
            title: move || format!("Chats ({})", unread.get()),
            action: (icons::PLUS, "New chat", || sheet(|| ux! { Text { "Who?" } })),
            Button { on_click: move || push("", move || ux! { Room { name: name } }), "Open" }
        }
    }
}

#[component]
fn Room(name: Signal<String>) -> impl IntoView {
    set_title(move || name.get());
    header_action(icons::SETTINGS, "Room settings", || sheet(|| ux! { Text { "Settings" } }));
    ux! { Text { "No messages yet" } }
}

let app = uxide::headless::Headless::mount(|| ux! { Rooms { name: signal("Tea".to_string()), unread: signal(2) } });
assert_eq!(app.title().as_deref(), Some("Chats (2)"));
app.click("Open");
assert_eq!(app.title().as_deref(), Some("Tea"));
app.click("Room settings");
```

The text of an action is what a screen reader says. With `None` for the icon the button shows it: `header_action(None, "Done", save)`. Several actions stand beside each other. One that was added in the component of an `if` goes away with it.

They stand at the end of the bar. `header_action(icons::TRASH, "Delete", ask).leading().destructive()` puts one at the start, beside the way back, and shows it in red. Since 0.2.

`hide_header: true` on a `Stack` removes the title bar, for screens that draw their own.

## Sheets and dialogs

A sheet slides up over the screen. With a `Stack` in it, it has a title bar and screens of its own: `push` and `pop` go to the stack on top. It is as tall as its content, scrolls when that is more than the screen, and closes when swiped down or with `dismiss()`. Something in it that fills the height, such as a `List`, opens it at half the screen on iOS, and the user can pull it up.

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

`Sheet::open` does the same as `sheet` and returns a handle. It closes that sheet, also when another one is over it, and tells who closed it. Since 0.1.2.

```rust
use uxide::prelude::*;

# fn hang_up() {}
# let app = uxide::headless::Headless::mount(|| {
let call = Sheet::open(|| ux! { Text { "Ada is calling" } });
call.on_dismiss(|by| if by == Dismissed::ByUser { hang_up() });

// Later, when the caller gives up:
call.dismiss();
# "" });
```

`call.is_open()` is reactive. `call.modal(true)` keeps the user from closing it, for a question that needs an answer; give it a button that does.

For buttons of your own use `Dialog`. `destructive` marks an action that cannot be undone; its button is red. Since 0.1.1.

```rust
use uxide::prelude::*;

fn ask_to_delete(id: u32, gone: Signal<Option<u32>>) {
    Dialog::new("Delete the entry?")
        .message("It cannot be brought back.")
        .action("Delete")
        .cancel("Keep")
        .destructive()
        .ask(move || gone.set(Some(id)));
}
# let app = uxide::headless::Headless::mount(|| { ask_to_delete(7, signal(None)); "" });
# assert_eq!(app.dialog_buttons(), ["Keep", "Delete"]);
```

`show()` instead of `ask(…)` shows one button, to say something. Without `action` and `cancel` the buttons are "OK" and "Cancel" in the language of the app; [`set_words`](device.md) changes them.

## A lock over the app

`cover` shows a screen over everything while something is true. Under it the app stays as it was: open screens, sheets, what was typed, how far a list was scrolled. The user cannot leave it, and screen readers do not find what is under it. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let locked = signal(false);
    // Not with `app_active()`: Control Center would lock the app too.
    effect(move || if app_state() == AppState::Background { locked.set(true) });
    cover(locked, move || ux! {
        View {
            grow: 1,
            justify: Justify::Center,
            padding: 24,
            Text { "Welcome back" }
            Button { on_click: move || locked.set(false), "Unlock" }
        }
    });
    ux! { Tabs { Tab { title: "Notes", icon: icons::HOME, Stack { title: "Notes", Text { "My notes" } } } } }
}

let app = uxide::headless::Headless::mount(App);
app.set_state(AppState::Background);
assert_eq!(app.texts(), ["Welcome back"]);
app.click("Unlock");
assert_eq!(app.texts(), ["My notes"]);
```

A sheet that the app opens meanwhile waits under the cover; one opened from the cover itself goes over it. This also serves for a first-run guide or "please update". It protects the screen, not the data: secrets belong in [`Secrets`](files.md#secrets).

## Addresses

An address, such as `/orders/7`, opens a screen from a link, from the browser's address bar and from your own code. List them in an enum, and connect it with `routes` in the root component:

```rust
use uxide::prelude::*;

#[derive(Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/orders")]
    Orders,
    #[route("/orders/{id}")]
    Order { id: u32 },
}

#[component]
fn App() -> impl IntoView {
    let tab = signal(0_usize);
    routes(
        // Which address is shown while no screen is pushed.
        move || if tab.get() == 0 { Page::Home } else { Page::Orders },
        // How to open an address.
        move |page| match page {
            Page::Home => tab.set(0),
            Page::Orders => tab.set(1),
            Page::Order { id } => {
                tab.set(1);
                push("Order", move || ux! { Order { id } });
            }
        },
    );

    ux! {
        Tabs {
            selected: tab,
            Tab { title: "Home", icon: icons::HOME, Stack { title: "Home", Home {} } }
            Tab { title: "Orders", icon: icons::LIST, Stack { title: "Orders", Text { "All orders" } } }
        }
    }
}

#[component]
fn Home() -> impl IntoView {
    ux! { View { Button { on_click: || go(Page::Order { id: 7 }), "Newest order" } } }
}

#[component]
fn Order(id: u32) -> impl IntoView {
    ux! { Text { "Order {id}" } }
}

let app = uxide::headless::Headless::mount(App);
app.click("Newest order");
assert_eq!((app.address().as_str(), app.texts()), ("/orders/7", vec!["Order 7".to_string()]));
app.back();
assert_eq!(app.address(), "/orders");
assert!(app.open_link("https://example.com/orders/8"));
assert_eq!(app.texts(), ["Order 8"]);
```

- The compiler checks every link: `go(Page::Order { id: 7 })` cannot name a screen that does not exist, and `match` reminds you to open each one.
- A `{field}` is a number, a `bool`, a `char`, a `String`, or a type of yours that implements `RouteValue`. After a `?` it may be left out: `#[route("/search?text={text}&page={page}")]` with `page: Option<u32>`.
- `go` to the address under the open screens closes them. `uxide::address()` is the current address, and it is reactive.
- It works the same with [two layouts](wide.md): both share the signal, and the open screen stays when the layout changes.

### In the browser

The address bar follows the app. "Back" closes the top screen or sheet, or returns to the previous tab; "forward" opens it again. This also works in an app without `routes`, only with no addresses.

The host must answer every unknown address with `index.html`; most have a setting for single-page apps. `uxide build web` also writes a `404.html` for hosts that show that file instead. If the site is in a folder, set [`web.base`](../reference/config.md).

### Links on phones

```toml
[app]
scheme = "myapp"              # myapp://orders/7
domains = ["example.com"]     # https://example.com/orders/7
```

A scheme of your own works at once. For a domain, the systems check that it is yours: Android looks for `/.well-known/assetlinks.json` on it and iOS for `/.well-known/apple-app-site-association`, which you upload yourself. On iOS a domain also needs `ios.team`. Domains have not been tried with a real site yet.
