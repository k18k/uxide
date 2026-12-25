# Photos, files, secrets, notifications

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
                        let form = Form::new().text("title", "Lunch").file("photo", file.clone());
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
- `send_form` sends fields and files the way a web form does (`multipart/form-data`). It reads the files into memory, so it is meant for photos and documents, not for films.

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

`share_file` opens the system's share dialog, `save_file` lets the user choose a place. The contents are a `String` or bytes, and go through memory. A browser downloads the file when it cannot share it, and always for `save_file`.

## Secrets

`storage` is a plain file. Keep tokens and passwords in `Secrets`: the Keychain on iOS, and on Android a file encrypted with a key from the Keystore.

```rust
use uxide::prelude::*;

fn restore_session(token: Signal<Option<String>>) {
    Secrets::get("token").or(|| None).then(move |saved| token.set(saved));
}

fn sign_out() {
    Secrets::remove("token").or(|| ()).run();
}
# let app = uxide::headless::Headless::mount(|| { restore_session(signal(None)); sign_out(); "" });
# assert_eq!(app.native_calls().len(), 2);
```

A browser has no such place, so an app that is also for the web [says what happens there](modules.md#platforms-without-the-module). The safest is to keep nothing: let the server set an `HttpOnly` cookie.

## Notifications

```rust
use uxide::prelude::*;

fn remind(order: u32) {
    Notifications::ask().or(|| false).then(move |allowed| {
        if allowed {
            let link = Some(format!("/orders/{order}"));
            Notifications::show(format!("order-{order}"), "Your order", "It arrives in an hour.", 3600, link).or(|| ()).run();
        }
    });
}
# let app = uxide::headless::Headless::mount(|| { remind(7); "" });
# app.reply_native("Notifications.ask", true);
# assert_eq!(app.native_calls().len(), 2);
```

`show(id, title, text, seconds, link)` works also when the app is closed by then. A tap opens the app at `link`, one of its [addresses](navigation.md#addresses). `cancel(id)` removes it.

- Android needs `permissions = ["android.permission.POST_NOTIFICATIONS"]` under `[android]`. It may show a notification some minutes late, and forgets planned ones when the phone restarts.
- Messages that a server sends (push) are not supported yet.

## In front or in the background

`app_active()` is `false` while the app is in the background or behind something else. It is reactive:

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
