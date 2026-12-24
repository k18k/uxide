# Uxide

[![CI](https://github.com/k18k/uxide/actions/workflows/ci.yml/badge.svg)](https://github.com/k18k/uxide/actions/workflows/ci.yml)

Write an app once, in Rust, and run it with each platform's own views: UIKit on iOS, Android views on Android, the DOM in the browser.

| iOS | Android | Web |
|---|---|---|
| <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/images/gallery-ios.jpg" alt="The gallery example on iOS" height="480"> | <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/images/gallery-android.jpg" alt="The gallery example on Android" height="480"> | <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/images/gallery-web.jpg" alt="The gallery example in a browser" height="480"> |

One source for all three: [examples/gallery](https://github.com/k18k/uxide/tree/main/examples/gallery).

Uxide is new (version 0.1). The built-in set covers a typical app with lists, forms, tabs and a server behind it; [ROADMAP.md](https://github.com/k18k/uxide/blob/main/ROADMAP.md) lists what exists and what is still missing.

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let count = signal(0);

    ux! {
        Stack {
            title: "Counter",
            View {
                padding: 24,
                gap: 16,
                Text { font_size: 28, bold: true, "Count: {count}" }
                Button { on_click: move || count.update(|n| *n += 1), "Add one" }
            }
        }
    }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
```

## Start

Install the command:

```bash
cargo install --git https://github.com/k18k/uxide uxide-cli
```

From a checkout of this repository, `cargo install --path crates/uxide-cli` does the same.

Create an app:

```bash
uxide new my-app
```

Inside `my-app`, run it on the platform you want:

```bash
uxide run web --watch
```

```bash
uxide run ios --hot
```

```bash
uxide run android --watch
```

```bash
uxide run ios android web --watch
```

The last one runs every platform at once (`uxide run all` does the same); each output line says which platform it is about.

To try a finished app instead, run one of the [examples](https://github.com/k18k/uxide/tree/main/examples) in a checkout of this repository. There, `cargo app` is the same command as `uxide`:

```bash
cd examples/gallery && cargo app run web
```

What you need installed:

| Platform | Needs |
|---|---|
| Web | Nothing but Rust. No Node, no bundler: Uxide builds the site and serves it itself. |
| iOS | A Mac with Xcode and an iOS simulator. |
| Android | Android Studio with the NDK (SDK Tools > NDK) and an emulator or a connected device. |

Uxide needs Rust 1.88 or newer, installed with [rustup](https://rustup.rs). Rust targets are added on first use. Development happens on a Mac; other systems are untested beyond the unit tests.

## Your project is only Rust

An app is a Cargo package with a `uxide.toml` next to `Cargo.toml`:

```
my-app/
  Cargo.toml
  uxide.toml
  AGENTS.md
  assets/icon.png
  src/lib.rs
```

There are no `ios/`, `android/` or `web/` folders to maintain. Uxide generates the Xcode project, the Gradle project and the web page from `uxide.toml` into `target/uxide/` on every run.

```toml
[app]
name = "My App"                # under the icon and in the title bar
id = "com.example.myapp"       # bundle id / application id
version = "1.0.0"
build = 1                      # grows with every store upload
icon = "assets/icon.png"       # one square image; every size is made from it

# Font files that ship with the app; use the family with Theme::font.
[[font]]
family = "Inter"
weight = 400
file = "assets/fonts/Inter-Regular.ttf"

[ios]
deployment_target = "18.0"
team = "ABCDE12345"            # for signing
[ios.info]                     # extra Info.plist entries
NSCameraUsageDescription = "Scan receipts"
[ios.build_settings]           # extra Xcode build settings

[android]
min_sdk = 26
permissions = ["android.permission.CAMERA"]
dependencies = ["androidx.camera:camera-core:1.4.0"]

[web]
title = "My App"
theme_color = "#ffffff"
lang = "en"
head = "<meta name=\"description\" content=\"…\">"
```

Only `[app]` with `name` and `id` is required. A misspelled key is an error, not silently ignored.

From the single icon Uxide makes the iOS app icon, every Android launcher density including the adaptive icon, and the web favicon, touch icon and manifest icons.

To ship:

```bash
uxide build web
```

```bash
uxide build ios
```

```bash
uxide build android
```

`uxide open ios` and `uxide open android` open the generated project in Xcode or Android Studio for signing and uploading.

## How it works

A component is a function that runs **once**. `ux!` describes what the user will see and use, as a tree of elements, and the backend creates one native view for each. (If you know Leptos: it is the counterpart of `view!`.)

State lives in signals. `"Count: {count}"` gets an effect that sets the text of that one label, so changing `count` updates that label and nothing else. There is no virtual DOM, no re-rendering and no diffing.

A property written as a closure is reactive in the same way:

```rust
Button { disabled: move || name.get().is_empty(), on_click: save, "Save" }
```

Parts of the screen can come and go. Only that part changes:

```rust
if count.get() >= 5 { Text { "That is a lot!" } }

for name in names.get() { Text { "Hello, {name}" } }

match posts.get() {
    Load::Loading => { Spinner {} }
    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
    Load::Ready(posts) => { PostList { posts: posts } }
}
```

Your own components are functions; their parameters become properties and nested elements arrive as `children`:

```rust
#[component]
fn Card(title: String, children: Children) -> impl IntoView {
    ux! {
        View {
            padding: 12,
            background: Color::Surface,
            corner_radius: 10,
            Text { bold: true, "{title}" }
            {children}
        }
    }
}
```

## What is included

| | |
|---|---|
| Layout | `View` (column), `Row`, `ScrollView`; `padding`, `gap`, `align`, `justify`, `grow`, `width`, `height` |
| Content | `Text`, `Button`, `TextInput`, `Image`, `Icon`, `Switch`, `Spinner`, `List` |
| Navigation | `Tabs` and `Tab` (icon, badge), `Stack`, `push`, `pop`, `replace`, `sheet`, `dismiss` |
| State | `signal`, `memo`, `effect`, `batch`, `provide_context` / `use_context` |
| Data | `query`, `mutation`, `invalidate`, `Request`, `storage` |
| Look | `Theme` with light and dark colors and a font; `background`, `corner_radius`, `border`, `opacity`; text size, weight, line height, alignment, line limit |
| Dialogs | `alert`, `confirm`, bottom sheets |
| Device | `open_url`, `share`, `copy_to_clipboard`, `haptic`, `locale`, `after`, `every` |
| Text input | keyboards (email, number, phone, URL), autofill hints, secure entry, multiline, submit, autofocus |

Any container takes `on_click`, so a card or a row can be tapped. `Icon` draws SVG path data (24×24, stroked), so icon sets like Lucide work by pasting the path; `uxide::icons` has a starter set.

`List` reuses its rows on every platform: each row is built once around a signal holding the index it shows, and scrolling only sets that signal. Its cost does not grow with the number of items, so use it for anything long; `for` creates a view for every item.

### Theme

Set the app's look once. Every color has a light and a dark value, and views follow the device's appearance or the mode you choose, live.

```rust
set_theme(
    Theme::new()
        .color(Color::Accent, 0xC2410C, 0xFB923C)
        .color(Color::Surface, 0xF5F5F4, 0x1C1917)
        .custom("brand", 0x0F766E, 0x5EEAD4)
        .font("Inter"),
);
set_theme_mode(Mode::Dark); // or Mode::Light, Mode::System

ux! { Text { color: Color::Custom("brand"), "Hello" } }
```

### Data from a server

`Request` is the same on every platform. Set what all requests share once:

```rust
http::set_base_url("https://api.example.com/v1");
http::set_header("Authorization", Some(&format!("Bearer {token}")));
```

Queries are cached by key, shared between the components that use the same key, and refetched when you invalidate them:

```rust
let todos = query::<Vec<Todo>>("todos", || Request::get("/todos"));

let profile = query_options::<Profile>(
    "profile",
    QueryOptions::new().stale_time(60_000).refetch_every(300_000).retries(2),
    || Request::get("/me"),
);

let add = mutation(|title: &String| Request::post("/todos").json(&NewTodo { title: title.clone() }));
add.run_then(title, |_: Todo| invalidate("todos"));

set_query_data("todos", updated); // update the cache directly
```

`todos.get()` is `Load::Loading`, `Load::Ready(value)` or `Load::Failed(message)`; `add.pending()` and `add.error()` are reactive too.

### Context

Hand a value to everything below a component without passing it through every level:

```rust
#[component]
fn App() -> impl IntoView {
    provide_context(Session { user: signal(None) });
    ux! { Screen {} }
}

#[component]
fn Screen() -> impl IntoView {
    let session = use_context::<Session>();
    // …
}
```

It also reaches pushed screens, sheets, list rows and event handlers.

## Hot reload

`uxide run ios --hot` loads a saved change into the running app in well under a second, without restarting it. Signals keep their values and you stay on the same tab.

The framework is loaded once as a shared library and holds all state. Only the app's code is rebuilt and loaded again; its root component runs once more, and every signal created at the same place as before takes over the old value.

Limits:

- iOS simulator only. On Android and the web, `--watch` rebuilds and restarts the app or reloads the page.
- A signal keeps its value only if its type comes from the standard library or the framework. A signal holding a type defined in the app starts fresh, because that type may have changed shape.
- Signals are matched by source file and creation order, so adding a signal above others in the same file can hand those below the wrong value when the types are equal.
- Screens pushed on a `Stack` close, and a focused text field loses focus.

## Testing without a device

The `headless` backend mounts a component the same way the native ones do, so a plain `cargo test` can click, type and answer network requests:

```rust
let app = Headless::mount(Posts);
assert_eq!(app.texts(), ["Loading posts…"]);

app.respond("https://example.com/posts", Ok((200, r#"[{"id": 1, "title": "First"}]"#)));
assert!(app.tap("First"));
assert_eq!(app.pushed_titles(), ["Post"]);
```

## Working with coding agents

Uxide is newer than what most models have learned, so an agent needs its documentation. The [`uxide` skill](https://github.com/k18k/uxide/blob/main/skills/uxide/SKILL.md) has it in short form, and its examples are tested together with the framework. Install it in your app's folder:

```bash
npx skills add k18k/uxide
```

`uxide new` also writes an `AGENTS.md` that points to the skill and the documentation. In an app without one, add this to your `AGENTS.md`:

```markdown
This app uses Uxide. Before you change the UI, load the `uxide` skill or read
https://raw.githubusercontent.com/k18k/uxide/main/skills/uxide/SKILL.md
```

Claude Code reads `CLAUDE.md` instead: create one with the line `@AGENTS.md`.

## Your own native elements

When the built-in elements are not enough, declare an element once and say what each platform shows. See `Slider` in [examples/tour](https://github.com/k18k/uxide/blob/main/examples/tour/src/lib.rs): a `UISlider` on iOS, a `SeekBar` on Android and a range input on the web, all bound to the same signal.

```rust
let native = Native::new("Slider");

#[cfg(target_os = "ios")]
let native = native.ios(move |mtm| { /* create and return a UIView */ });

#[cfg(target_os = "android")]
let native = native.android("com.example.myapp.Slider", move |view| { /* connect it to signals */ });

#[cfg(target_arch = "wasm32")]
let native = native.web(move |document| { /* create and return an Element */ });
```

On Android the element is a `View` subclass written in Kotlin or Java in the app's `android/` folder (for example [Slider.kt](https://github.com/k18k/uxide/blob/main/examples/tour/android/com/example/tour/Slider.kt)); Uxide copies those sources into the generated project.

## This repository

| Path | What it is |
|---|---|
| `examples/` | Complete apps: `gallery`, `weather` and `tour`, which shows most of the framework. |
| `crates/uxide/` | The framework: signals, elements, and the iOS, Android, web and headless backends. |
| `crates/uxide-macros/` | `ux!`, `#[component]`, `#[uxide::main]`. |
| `crates/uxide-cli/` | The `uxide` command and the templates of the generated platform projects. |
| `skills/uxide/` | What coding agents need to know to build an app. |
| `docs/` | [How it works inside](https://github.com/k18k/uxide/blob/main/docs/architecture.md) and [how to release it](https://github.com/k18k/uxide/blob/main/docs/releasing.md). |
| `demo/` | Scripts for a hands-free screen recording: `demo/play.sh` creates an app, runs it on the three platforms and types it step by step in VS Code. |

```bash
cargo test --workspace
```

`scripts/check.sh` runs everything CI checks on the code. To take part, read [CONTRIBUTING.md](https://github.com/k18k/uxide/blob/main/CONTRIBUTING.md); coding agents get their rules from [AGENTS.md](https://github.com/k18k/uxide/blob/main/AGENTS.md). Changes are listed in [CHANGELOG.md](https://github.com/k18k/uxide/blob/main/CHANGELOG.md).

## License

MIT or Apache-2.0, at your option.
