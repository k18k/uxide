# Photos, files, secrets, notifications

This page shows how to take and choose photos and files, hand files out, keep secrets, and show notifications.

## Photos and files

```rust
use uxide::prelude::*;

#[component]
fn Receipt() -> impl IntoView {
    let photo = signal(None::<PickedFile>);
    let status = signal(String::new());

    ux! {
        View {
            gap: 12,
            Button { on_click: move || take_photo(move |file| photo.set(Some(file))), "Take a photo" }
            Button { on_click: move || pick_photo(move |file| photo.set(Some(file))), "Choose a photo" }
            if let Some(file) = photo.get() {
                Image { source: file.url.clone(), height: 200, alt: "The receipt" }
                Button {
                    on_click: move || {
                        let form = FormData::new().text("title", "Lunch").file("photo", file.clone());
                        Request::post("/receipts").send_form(form, move |answer| {
                            status.set(if answer.is_ok() { "Sent" } else { "Not sent" }.to_string());
                        });
                    },
                    "Send"
                }
            }
            Text { "{status}" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Receipt);
# app.click("Take a photo");
# assert_eq!(app.native_calls(), ["Files.takePhoto({})"]);
```

| | |
|---|---|
| `pick_photo(\|file\| …)` | A photo from the library. No permission is needed. |
| `take_photo(\|file\| …)` | The camera, or the library where there is no camera. iOS needs `NSCameraUsageDescription` under [`[ios.info]`](../reference/config.md). |
| `pick_file(\|file\| …)` | Any file |

- The closure runs only if the user chose something.
- A `PickedFile` has `url`, `name`, `mime` and `size`. Its `url` works as the `source` of an `Image`, and `read` gives its bytes. The copy lives as long as the app runs.
- On phones a photo arrives as an upright JPEG, at most 2560 pixels long, without the place where it was taken. In a browser you get the file as it is.
- `Request::post(url).body("text/xml", document)` sends anything else, such as XML or bytes. Since 0.1.2.
- `send_form` sends fields and files the way a web form does (`multipart/form-data`). It reads the files into memory, so it is meant for photos and documents, not for films. Those go with [`upload`](network.md#uploads).
- [`uxpdf`](pdf.md) makes PDF documents from components. Uxide has nothing to show one: hand it to `share_file` or `save_file`.

## Handing out files

```rust
use uxide::prelude::*;

#[component]
fn Export(report: String) -> impl IntoView {
    let status = signal("");
    let copy = report.clone();
    let save = move || {
        save_file("report.csv", "text/csv", copy.clone(), move |saved| {
            status.set(match saved {
                Ok(true) => "Saved",
                Ok(false) => "",
                Err(_) => "Could not be saved",
            });
        });
    };
    ux! {
        View {
            Button { on_click: move || share_file("report.csv", "text/csv", report.clone()), "Share" }
            Button { on_click: save, "Save" }
            Text { text: move || status.get() }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Export { report: "a,b" } });
# app.click("Save");
# app.reply_native("Exports.save", true);
# assert_eq!(app.texts(), ["Saved"]);
```

`share_file` opens the system's share dialog, `save_file` lets the user choose a place. The contents are a `String` or bytes, and go through memory. A browser downloads the file when it cannot share it, and always for `save_file`. Since 0.1.1.

## Secrets

`storage` is a plain file. Keep tokens and passwords in `Secrets`.

```rust
use uxide::prelude::*;

fn restore_session(token: Signal<Option<String>>) {
    Secrets::get("token").then(move |saved| token.set(saved));
}

fn sign_out() {
    Secrets::remove("token").run();
}
# let app = uxide::headless::Headless::mount(|| { restore_session(signal(None)); sign_out(); "" });
# assert_eq!(app.native_calls().len(), 2);
```

| Platform | Where a secret is |
|---|---|
| iOS | The Keychain, on this device only |
| Android | A file, encrypted with a key that never leaves the Keystore |
| Web | IndexedDB, encrypted with a key that no script can read out. Since 0.1.2. |

In a browser this protects against stolen files, but not against a foreign script in your page: that could ask for the secret like your app does. If you have a server of your own, an `HttpOnly` cookie is safer there. Browsers do this only for pages with HTTPS, and on `localhost`.

## A folder for your own files

Some crates keep files themselves and ask for a folder: a database, a downloaded model, a log. `data_dir()` gives them one that exists, is backed up and goes away with the app; `cache_dir()` one the system may empty when space is short. Since 0.1.2. Any thread may ask, since 0.11. In a test with `Headless` only the thread of the test may, because each test has folders of its own.

```rust
use uxide::prelude::*;

fn open_log() -> Option<std::fs::File> {
    std::fs::File::create(data_dir()?.join("log.txt")).ok()
}
# let app = uxide::headless::Headless::mount(|| "");
# assert!(open_log().is_some());
```

Both are `None` on the web, where `std::fs` does not work: use [`storage`](device.md) there. In a test, every app has folders of its own that are deleted at the end.

## Notifications

```rust
use uxide::prelude::*;

fn remind(order: u32) {
    Notifications::ask().or(|| false).then(move |allowed| {
        if allowed {
            Notification::new(format!("order-{order}"), "Your order", "It arrives in an hour.")
                .link(format!("/orders/{order}"))
                .after(3600)
                .show();
        }
    });
}
# let app = uxide::headless::Headless::mount(|| { remind(7); "" });
# app.reply_native("Notifications.ask", true);
# assert_eq!(app.native_calls().len(), 2);
```

It comes also when the app is closed by then; without `after` it comes at once. A tap opens the app at `link`, one of its [addresses](navigation.md#addresses). The first text is the id: a later one with the same id takes its place, and `Notifications::cancel(id)` removes it. Since 0.11; before, it was `Notifications::show` with five arguments.

`Notifications::badge(count)` sets the number on the icon of the app, and 0 takes it away. In an effect it follows a signal: `effect(move || Notifications::badge(unread.get()))`. Since 0.11.

- iOS and the Mac show the number only if the user allows notifications. In a browser it needs an installed app.
- On Android the number belongs to the notifications that are shown: without one there is none, and many phones have a dot in its place. `cancel` those that the user has read.
- Android may show a notification some minutes late.
- There are no pictures in a notification, and none that comes again every day: plan each one.
- A server can send some too: see [Messages from a server](push.md).

### Buttons

A `Notification` can have buttons, and one of them can ask for a text. A press does not open the app: it runs the function that `Notifications::on_button` got, also while the app is closed, and takes the notification away. Since 0.11, on iOS and Android.

```rust,ignore (needs the parts of an app around it)
use uxide::prelude::*;

fn tell(chat: &Chat) {
    Notification::new(&chat.id, &chat.name, &chat.last)
        .link(format!("/chats/{}", chat.id))
        .reply("answer", "Answer")
        .button("read", "Mark as read")
        .show();
}

#[uxide::wake]
fn wake() {
    Notifications::on_button(async |pressed| match pressed.button.as_str() {
        "answer" => send(&pressed.id, &pressed.text).await,
        _ => mark_as_read(&pressed.id).await,
    });
}

#[uxide::main(ios, android, web)]
fn main() {
    wake();
    uxide::launch(App);
}
```

- `pressed` has the `id` of the notification, the `button`, the `text` of the user and the `link`.
- There may be no screen when it runs, so it works with `data_dir`, `Secrets` and your own requests. It has some ten seconds.
- Android shows three buttons, and iOS shows them after a long press.
- On Linux, Windows and the Mac the notification comes without buttons. In a browser nothing comes.
- In a test the user is `app.press_notification("7", "answer", "On my way")`.

## In front or in the background

`app_active()` is `false` while the app is in the background or behind something else, such as Control Center or the system's question for Face ID. `app_state()` tells these apart: `Active`, `Covered` or `Background`. Both are reactive. Since 0.1.2: `app_state`.

```rust
use uxide::prelude::*;

#[component]
fn Messages() -> impl IntoView {
    effect(|| {
        if app_active() {
            invalidate("messages"); // load again when the user comes back
        }
    });
    ux! { Text { "Messages" } }
}
# uxide::headless::Headless::mount(Messages).set_active(false);
```
