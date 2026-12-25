# Testing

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
| `click("Label")` | Clicks an enabled `Button` |
| `tap("Text")` | Taps the container with `on_click` that shows this text or has this `label` |
| `type_text("Placeholder", "…")`, `submit("Placeholder")` | Types into a field, presses return in it; the `label` works too |
| `toggle(0)`, `select_row(3)` | Flips the first switch, taps a row of a `List` |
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
| `set_locale("pl-PL")`, `set_env("NAME", "value")` | What `locale`, `language` and `env` return |

Most of them return `false` when they find nothing, so wrap them in `assert!`.

## Looking

| | |
|---|---|
| `texts()`, `buttons()`, `icons()`, `images()` | What the visible screen shows: the top sheet, or the selected tab with the top screen of its stack |
| `is_disabled("Label")` | `Some(true)`, `Some(false)`, or `None` without such a button or tappable container |
| `tabs()`, `tab_badges()`, `pushed_titles()`, `sheets()` | Where the user is |
| `labels()`, `is_selected("Text")` | What [screen readers](accessibility.md) get |
| `dialogs()`, `dialog_buttons()` | Open dialogs, as `"title: message"`, and the buttons of the first |
| `shapes("Label")`, `hold("Label", Some((x, y)))` | What a [`Canvas`](canvas.md) draws; a finger resting on it |
| `native_calls()`, `native_data("Chart")` | What reached [native code](modules.md#test-it) and native elements |
| `pending_requests()`, `sent_requests()` | Network |
| `stored("key")`, `clipboard()`, `shared()`, `opened_urls()` | What reached the device |
| `errors()` | Panics in handlers. A handler that panics does not end the test, so check that this is empty. |

## What tests do not cover

They run your components, not UIKit, Android or the DOM. `uxide build web` is a quick check that the app also compiles for a real platform; how it looks you can only see by running it.
