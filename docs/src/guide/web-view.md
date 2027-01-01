# Web pages and files in the app

This page shows how to ship files with an app, and how to show a web page in it and talk with that page. Since 0.1.2.

## Files that ship with the app

Name a folder in `uxide.toml`, and everything in it is part of the app: pictures, sounds, pages, data to start with. The icon and the fonts stay out, since they ship in a form of their own.

```toml
[app]
assets = "assets"
```

`asset` gives the address of a file, for an `Image`, a `WebView` or native code. `read_asset` reads it:

```rust
use uxide::prelude::*;

#[component]
fn Empty() -> impl IntoView {
    let tip = signal(String::new());
    read_asset("tips/first.txt", move |file| {
        if let Ok(bytes) = file {
            tip.set(String::from_utf8_lossy(&bytes).into_owned());
        }
    });
    ux! {
        View {
            Image { source: asset("images/empty.png"), width: 120, height: 120, alt: "" }
            Text { "{tip}" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Empty);
# assert_eq!(app.images(), ["asset:images/empty.png"]);
```

In a test, `read_asset` reads the real file. For a short text that is always needed, Rust's `include_str!` is simpler. Native code finds the files in the folder `assets` of the bundle on iOS, in `app` of the assets on Android, and under `assets/` on the web.

## A page in the app

`WebView` shows terms, a help page, a sign-in or a payment step. It fills the space it gets, so give it `grow` or a `height`.

```rust
use uxide::prelude::*;

#[component]
fn SignIn() -> impl IntoView {
    let (code, problem) = (signal(String::new()), signal(String::new()));
    ux! {
        View {
            grow: 1,
            Text { color: Color::Danger, text: problem }
            WebView {
                source: "https://login.example.com/start",
                grow: 1,
                on_error: move |reason| problem.set(reason),
                on_navigate: move |url: &str| match url.strip_prefix("https://example.com/done?code=") {
                    Some(found) => {
                        code.set(found.to_string());
                        false // stay here
                    }
                    None => true,
                },
            }
        }
    }
}

let app = uxide::headless::Headless::mount(SignIn);
assert_eq!(app.web_navigate("https://login.example.com/step2"), Some(true));
assert_eq!(app.web_navigate("https://example.com/done?code=42"), Some(false));
```

| Property | |
|---|---|
| `source` | The address of a page, also one from `asset`; follows signals |
| `html` | The page itself |
| `before` | JavaScript that runs in each page before its own scripts. Since the next version |
| `on_load`, `on_error` | A page is there, or cannot be loaded |
| `on_navigate` | Whether the page may go to an address |
| `on_message` | A text from the page |
| `page` | A handle from `web_page()`: `run(script)`, `post(text)`, `back()`, `reload()` |
| `media: true` | The page may use the camera and the microphone, and play sounds by itself. The app needs the permissions too: `NSCameraUsageDescription` and `NSMicrophoneUsageDescription` under `[ios.info]`, `CAMERA` and `RECORD_AUDIO` under `[android]`. In a browser this also lets a page given as `html` or as an asset read the app's data, so use it only for pages you wrote. |

Many providers of a sign-in refuse web views; use [`sign_in`](sign-in.md) for those, which opens the browser of the system, or open any page there with `open_url` and come back with a [link](navigation.md#links-on-phones).

## Talking with a page

A page and the app send each other texts. This works for pages that you give as `html` or as an asset, the same on every platform:

```html
<button onclick="uxide.post('tapped')">Tap</button>
<script>
  window.addEventListener("uxide", (event) => console.log(event.detail));
</script>
```

```rust
use uxide::prelude::*;

#[component]
fn Board() -> impl IntoView {
    let (page, taps) = (web_page(), signal(0));
    ux! {
        View {
            grow: 1,
            WebView { page: page, source: asset("board.html"), grow: 1, on_message: move |_| taps.update(|n| *n += 1) }
            Button { on_click: move || page.post("clear"), "Clear" }
            Text { "{taps} taps" }
        }
    }
}

let app = uxide::headless::Headless::mount(Board);
app.web_message("tapped");
assert_eq!(app.texts(), ["1 taps"]);
```

For anything richer than a text, use JSON on both sides. With `on_message`, any page that the `WebView` shows can send texts, so check them, and do not combine it with pages you do not trust.

## Something for the start of a page

`WebPage::run` needs a page that is there. What a page asks for at its start, such as settings, comes with `before`:

```rust
use uxide::prelude::*;

#[component]
fn Board(dark: bool) -> impl IntoView {
    let theme = if dark { "dark" } else { "light" };
    ux! {
        WebView { source: "https://example.com/board", before: format!("window.settings = {{ theme: '{theme}' }}"), grow: 1 }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Board { dark: true } });
# assert!(app.native_data("WebView").unwrap()["before"].as_text().unwrap().contains("'dark'"));
```

- Put it on `window`: a `const` of the script is not seen by the page. Write a text from a user with `uxv::json!(text).to_string()`, so that a quote in it ends nothing.
- It runs again in every page that a link leads to, also one of somebody else. If it hands over a secret, look first: `if (location.origin === "https://example.com") …`. The frames inside of a page do not get it.
- It stays as it was when the view was made. For what changes later use `post` or `run`.
- On Android an app that uses it gets the library [androidx.webkit](https://developer.android.com/jetpack/androidx/releases/webkit), under the Apache License 2.0. On a phone whose web view is too old for it, the first scripts of the page may run before.

## In a browser

There a `WebView` is an `<iframe>`, and browsers keep pages of different sites apart:

- Many sites refuse to be shown inside another page.
- `before` runs only in the page that you give as `html` or as an asset.
- `on_error` does not run, and `on_navigate`, `run` and `back` work for your own pages only.
- A page from another server talks with `parent.postMessage({ uxide: "text" }, "*")`, and gets `{ uxidePost: "text" }` as a `message`.
