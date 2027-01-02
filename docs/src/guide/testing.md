# Testing

This page shows how to test an app: without a device with `cargo test`, and on real views with `uxide test`.

The `headless` backend mounts a component without a screen, the same way the native ones do. A plain `cargo test` can click, type and answer requests.

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn Search() -> impl IntoView {
    let text = signal(String::new());
    let results = query_with::<Vec<String>>(
        move || format!("search/{}", text.get()),
        QueryOptions::new(),
        move || Request::get(format!("https://example.com/search?q={}", text.get())),
    );

    ux! {
        View {
            TextInput { value: text, placeholder: "Search" }
            match results.get() {
                Load::Loading => { Text { "Searching…" } }
                Load::Failed(error) => { Text { "{error}" } }
                Load::Ready(names) => {
                    for name in names.clone() { Text { "{name}" } }
                }
            }
        }
    }
}

let app = Headless::mount(Search);
assert!(app.type_text("Search", "ada"));
assert_eq!(app.texts(), ["Searching…"]);

assert!(app.respond("https://example.com/search?q=ada", Ok((200, r#"["Ada Lovelace"]"#))));
assert_eq!(app.texts(), ["Ada Lovelace"]);
```

## Acting

| | |
|---|---|
| `click("Text")` | Presses what has this text or `label`: a `Button`, or else a container with `on_click`, a `Switch` (since 0.6), a tab or a row. `false` when it is disabled |
| `tap("Text")` | Taps only a container with `on_click`, also when a button in it has the same text |
| `type_text("Placeholder", "…")`, `submit("Placeholder")` | Types into a field, presses return in it; the `label` works too |
| `toggle(0)`, `select_row(3)` | Flips the first switch, taps a row of a `List` |
| `choose("Germany")`, `slide("Volume", 0.5)` | [Options, menus and sliders](controls.md#in-tests) |
| `press_key("Ctrl+S")` | A key of a real keyboard, for [`on_key` and `shortcut`](keys.md) |
| `long_press`, `drag`, `pinch`, `swipe_row`, `move_row`, `pull_to_refresh` | [Gestures](gestures.md) |
| `back()` | Presses the back button |
| `respond(url, Ok((200, "…")))`, `respond(url, Err("offline"))` | Answers a waiting request |
| `socket_open(url)`, `socket_receive(url, "…")`, `socket_lose(url)` | Plays the server of a [socket](network.md); `socket_sent(url)` shows what it got |
| `progress(url, 50, Some(100))` | Moves a download or an upload forward; `respond` ends it |
| `answer_dialog(true)` | Confirms a dialog |
| `open_link("/orders/7")`, `address()` | Opens a link; where the user is |
| `resize(1280, 800)` | Changes the window; an app starts as a phone, 390 by 844 |
| `advance(1_000)` | Lets time pass, so that timers fire |
| `select_tab("Title")` | Taps a tab |
| `swipe_away_sheet()` | Closes the top sheet as the user does |
| `set_time(ms)`, `set_state(AppState::Background)` | The time of day; whether the app is in front |
| `respond_with(url, Response::new(429).with_header(…))` | An answer with headers |
| `answer_from(&api::router(app))` | Lets your own [server](server.md) answer the waiting calls, and send to the open subscriptions |
| `stream_lose("/rpc/todos.added")` | Cuts a [subscription](server.md#subscriptions) |
| `Headless::mount_in("pl-PL", App)` | Mounts the app on a phone in another language |
| `set_locale("pl-PL")`, `set_env("NAME", "value")` | What `locale`, `language` and `env` return |
| `set_text_scale(2.0)` | [Larger texts](accessibility.md#large-text), as in the settings of the system |
| `set_reduced_motion(true)` | [Less motion](motion.md#less-motion), as in the settings of the system |
| `grant(…)`, `deny(Permission::Camera)` | What the user has [allowed](permissions.md) |
| `use_database()`, `use_database_of(&other)` | Runs every [`Database`](database.md#in-tests) in a real SQLite; the second goes on with that of another app, as after a restart |
| `fail_database("disk full")` | Lets the next call of a database fail |
| `reply_native("Module.function", value)`, `fail_native`, `remove_module`, `native_event` | Plays [native code](modules.md#test-it) and native elements |
| `web_message("text")`, `web_navigate(url)` | Plays the page in a [`WebView`](web-view.md) |
| `sign_in("notes://signed-in?code=abc")` | Ends the page that [`sign_in`](sign-in.md) has opened |
| `receive_push(&message)` | A [message from a server](push.md) arrives |
| `press_notification("chat-7", "answer", "Yes")` | The user presses [a button of a notification](files.md#buttons), here one that asks for a text |

Most of them return `false` when they find nothing, so wrap them in `assert!`.

- Since 0.1.2: `select_tab`, `swipe_away_sheet`, `mount_in`, `answer_from`, `respond_with`, `progress`, `set_time`, `set_state`, `set_env`, `set_text_scale`, `grant`, `deny`, `native_event`, the gestures, and the functions for sockets and a `WebView`.
- Since 0.2: `choose`, `slide`, `press_key`, `sign_in`, and `click` for anything but a `Button`; before, only `tap` pressed other things.
- Since 0.3: `receive_push`.
- Since 0.4: `stream_lose`.
- Since 0.6: `use_database`, `use_database_of`, `fail_database`, `database`.
- Since 0.9: `set_reduced_motion`.

## Looking

| | |
|---|---|
| `texts()`, `buttons()`, `icons()`, `images()` | What the visible screen shows: the top sheet, or the selected tab with the top screen of its stack |
| `is_disabled("Label")` | `Some(true)`, `Some(false)`, or `None` without such a button or tappable container |
| `tabs()`, `tab_badges()`, `pushed_titles()`, `sheets()` | Where the user is |
| `title()`, `header_actions()` | The title bar of the visible screen and the names of its buttons, which `click("Label")` presses |
| `focused()`, `scrolled_to()`, `is_refreshing()` | The field with the cursor, where [code has scrolled to](scrolling.md), and whether a list loads again |
| `labels()`, `is_selected("Text")`, `unnamed_controls()` | What [screen readers](accessibility.md) get, and what has no name for them |
| `dialogs()`, `dialog_buttons()` | Open dialogs, as `"title: message"`, and the buttons of the first |
| `shapes("Label")`, `hold("Label", Some((x, y)))` | What a [`Canvas`](canvas.md) draws; a finger resting on it |
| `database("notes.db").read::<(String,)>("SELECT …")` | What is in a [database](database.md#in-tests); `run` changes it |
| `native_calls()`, `native_data("Chart")` | What reached [native code](modules.md#test-it) and native elements |
| `pending_requests()`, `sent_requests()` | Network |
| `stored("key")`, `clipboard()`, `shared()`, `opened_urls()` | What reached the device |
| `errors()` | Panics in handlers. A handler that panics does not end the test, so check that this is empty. |

Since 0.1.1: `labels`, `is_selected`, `dialog_buttons`, `native_data`. Since 0.1.2: `title`, `header_actions`, `focused`, `scrolled_to`, `is_refreshing`, `unnamed_controls`, `shapes`, `hold`.

## The same test on real views

`Headless` runs your components, not UIKit, Android or the DOM. Tests in a module with `#[uxide::tests]` run on both: `cargo test` runs them without a device, and `uxide test` on a simulator, an emulator, in a browser and on a Mac, with real touches and a real keyboard. Since 0.1.2, on a Mac since 0.6.

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let (name, sent) = (signal(String::new()), signal(false));
    ux! {
        View {
            TextInput { value: name, placeholder: "Name" }
            Button { on_click: move || sent.set(true), "Send" }
            if sent.get() { Text { "Hello, {name}!" } }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn greets_who_signs_in(app: Driver) {
        app.type_into("Name", "Ada").await;
        app.tap("Send").await;
        app.see("Hello, Ada!").await;
    }
}
```

```bash
cargo test                       # without a device
uxide test ios android web mac   # on real views; also `uxide test all`
uxide test ios --only greets     # the tests with this in their name
```

A test is an `async fn` that takes a `Driver`. It starts the whole app, finds things by the texts and labels a user knows, and each step waits up to five seconds for what it needs.

| | |
|---|---|
| `tap("Text")`, `long_press("Text")` | A button, a row, a tab, the button of a dialog. Scrolls there first if needed. |
| `type_into("Name", "…")`, `submit("Name")` | A field, by its placeholder or label |
| `choose("Country", "Germany")` | Opens a `Select` or a menu, and takes an entry. Since 0.2. |
| `press_key("Ctrl+S")` | A key of a real keyboard. Apple's tool cannot press all of them: Enter, Escape and Backspace do nothing on iOS. Since 0.2. |
| `back()` | The screen before |
| `answer_call()`, `end_call()`, `mute_call(true)` | What the user does to [a call of the system](push.md#calls-that-ring). `end_call` declines one that rings. Android has a screen only for a call that rings, so the rest is for iOS and `cargo test`. Since 0.11. |
| `see("part of a text")`, `see_no("…")` | Waits until it is there, or gone |
| `texts()` | Every text and label |
| `respond(url, Ok((200, "…")))` | Answers a request of the app. During a test no request of the app goes to a server. |
| `size("Text")` | `Some((width, height))` in points, `None` without a device |
| `screenshot("name")` | A picture in `target/uxide`. Failed tests on phones leave one too. In a browser there are no pictures. |
| `headless()` | The [`Headless`](#acting) of `cargo test`, `None` on a device |

On a device each test starts with an app that has stored nothing. It has an id of its own, so the app you may have there keeps its data. What a `List` has not built yet, because it is far from the screen, is not found there.

There is one such module in an app. It needs no `#[cfg(test)]`, and ordinary tests with `#[test]` may stay in it; those run with `cargo test` only. For a device the module is compiled into the app, where `dev-dependencies` do not exist.

On a Mac the window of the test is transparent and stays behind all others, and the app clicks and types in it by itself. So you can go on working, and macOS asks for no permission. Buttons, rows and fields are used directly there, once it is clear that nothing lies over them, and a menu is not opened before an entry is chosen. Files are in a new folder for each test.

iOS and macOS need Xcode, a browser means Chrome or a relative of it. Apps for Linux cannot be tested this way yet. Phones on a cable work for Android only.

## What tests do not cover

How it looks: nothing compares a picture of the screen with an older one yet. `uxide build web` is a quick check that the app also compiles for a real platform.
