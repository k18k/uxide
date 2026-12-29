# Live connections and large files

This page shows how to keep a WebSocket open, and how to download and upload files of any size. Since 0.1.2.

## WebSockets

If the messages come only from the server, and the server is in Rust, a [subscription](server.md#subscriptions) is less work: it has types, misses nothing after a lost connection, and sends the token of the user.

`socket` opens a connection that stays open while the screen is shown, and runs the closure with every message:

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    name: String,
    text: String,
}

#[component]
fn Chat() -> impl IntoView {
    let lines = signal(Vec::<Line>::new());
    let draft = signal(String::new());
    let chat = socket("wss://example.com/chat", move |line: Line| lines.update(|lines| lines.push(line)));
    let send = move || {
        if chat.send(&Line { name: "Ada".into(), text: draft.get_untracked() }) {
            draft.set(String::new());
        }
    };
    ux! {
        View {
            for line in lines.get() { Text { text: format!("{}: {}", line.name, line.text) } }
            if !chat.is_open() { Text { "Connecting…" } }
            TextInput { value: draft, placeholder: "Message", on_submit: send }
        }
    }
}

let app = uxide::headless::Headless::mount(Chat);
let url = "wss://example.com/chat";
assert_eq!(app.texts(), ["Connecting…"]);
app.socket_open(url);
app.type_text("Message", "Hello");
app.submit("Message");
assert_eq!(app.socket_sent(url), [r#"{"name":"Ada","text":"Hello"}"#]);
app.socket_receive(url, r#"{"name":"Grace","text":"Hi!"}"#);
assert_eq!(app.texts(), ["Grace: Hi!"]);
```

- Messages are JSON. `socket_text` gives the texts as they are, and `socket_bytes` the bytes of a binary format such as protobuf. `send_text` and `send_bytes` send them.
- `send` returns `false`, and sends nothing, while there is no connection.
- A lost connection is made again: after 1, 2, 4… and at most 30 seconds, and at once when the user comes back to the app. The system closes connections of apps in the background.
- `is_open` is reactive. Say who you are, and load what was missed, in an effect that reads it: it runs after every new connection.
- The headers set with `http::set_header` are not sent, because a browser cannot send any. Put a short-lived token into the address or into the first message.
- An address without a host, like `/chat`, uses `http::set_base_url`.

## Downloads

`download` writes the answer into a file instead of the memory, so it may be large:

```rust
use uxide::prelude::*;

#[component]
fn Film() -> impl IntoView {
    let state = signal("".to_string());
    let load = move || {
        Request::get("https://example.com/film.mp4").download(
            "film.mp4",
            move |progress| state.set(format!("{:.0} %", progress.fraction().unwrap_or(0.0) * 100.0)),
            move |file| match file {
                Ok(file) => file.save(|_| {}),
                Err(error) => state.set(error),
            },
        );
    };
    ux! { View { Button { on_click: load, "Download" } Text { "{state}" } } }
}

let app = uxide::headless::Headless::mount(Film);
app.click("Download");
app.progress("https://example.com/film.mp4", 50, Some(100));
assert_eq!(app.texts(), ["50 %"]);
app.respond("https://example.com/film.mp4", Err("offline"));
assert_eq!(app.texts(), ["offline"]);
```

- You get a [`PickedFile`](files.md): show it, `read` it, or hand it out with `share` and `save`. It is a temporary copy.
- `fraction()` is `None` when the server does not say how large the file is.
- `download` and `upload` return a `Transfer`. It goes on when the screen closes; `cancel()` stops it.
- An answer such as 404 is an error here.
- A browser keeps the file where it likes, often in memory.

## Uploads

`Request::put(url).upload(&file, |progress| …, |answer| …)` sends a picked file as the body, straight from where it is. For a form with fields use [`send_form`](files.md), which goes through memory.

Transfers stop when the system ends the app. Going on in the background is not supported yet: the user has to keep the app open.

## A server on your computer

Android 17 lets an app reach the local network only with the permission `android.permission.ACCESS_LOCAL_NETWORK`. Apps started with `uxide run` have it. A released app that talks to devices nearby has to list it under `permissions` and ask for it.
