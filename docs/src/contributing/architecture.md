# Architecture

This page explains how Uxide works inside, and which files to change for what.

## The idea

A component is a function that runs once. It returns a tree of `Node`s, and a backend creates one native view for each. After that the tree is not needed: each property that depends on a signal has its own effect, and the effect sets that property on that view.

```text
ux! { ... }  ->  tree of Nodes  ->  backend  ->  native views
                                                      ^
signal changes  ->  the effects that read it  --------+
```

There is nothing to render again and nothing to compare.

## The crates

| Crate | Job |
|---|---|
| `uxide` | Signals, elements, navigation, queries, theme and the backends |
| `uxide-macros` | Turns `ux!` into calls of the builder methods in `uxide` |
| `uxide-cli` | The `uxide` command: generates the platform projects, builds and runs them |

An app depends on `uxide` only, which re-exports the macros.

## From a click to a changed label

```rust
# use uxide::prelude::*;
# #[component]
# fn Counter() -> impl IntoView {
#     let count = signal(0);
#     ux! {
Text { "Count: {count}" }
Button { on_click: move || count.update(|n| *n += 1), "Add one" }
#     }
# }
# let app = uxide::headless::Headless::mount(Counter);
# app.click("Add one");
# assert_eq!(app.texts(), ["Count: 1"]);
```

1. `ux!` (`crates/uxide-macros`) turns `name: value` into `.name(value)`. A closure without arguments, `name: move || value`, becomes `.name_with(closure)`. A text that mentions `{count}` becomes such a closure too.
2. The builder (`crates/uxide/src/view.rs`) stores each property as a `Prop`: `Static` or `Dynamic`.
3. The backend creates the view. A `Static` value is set once. A `Dynamic` one gets an effect (`reactive.rs`), which records the signals it reads.
4. The native button calls its handler inside `platform::guard`, which turns a panic into a message on the screen.
5. `count` changes, and only the effects that read it run. One of them sets the text of one label.

An `if`, `match` or `for` is a `Dynamic` node: a region whose children are replaced when it changes. What belongs to the old children, such as effects, timers and requests, ends with them.

## Threads

Components, signals and handlers always run on the main thread. Threads are for what an app sends there: `background`, `background_job`, or a runtime of its own.

- UIKit, Android's views and the DOM may be touched only from the main thread, so a core on several threads would have to send everything back.
- A browser gives an app one thread. With threads by default one of the three platforms would behave differently.
- Handlers, values in signals and contexts stay plain values, without `Send + Sync` and `Arc<Mutex<_>>`, and signals cost less than atomics and locks.
- An app waits for the network far more often than for the processor, and async code on one thread covers that.
- Tests always go the same way.

A signal changes its views at once, not at the end of a frame, so the next line of a handler can already rely on it. `batch` groups several changes, and `on_frame` and `on_report` do so by themselves. The platforms lay out and draw once for a frame in any case.

## The backends

| File | Platform | How it reaches the views |
|---|---|---|
| `ios.rs` | UIKit | directly, through `objc2` |
| `android.rs` | Android views | through JNI, with the Kotlin class `dev.uxide.Bridge` and a few others in the CLI's templates |
| `web.rs` | the DOM | through `web-sys` |
| `ios.rs` with `ios/mac.rs` | UIKit on macOS, through Mac Catalyst | like iOS |
| `gtk.rs` | GTK 4, on Linux | directly, through `gtk4` |
| `windows.rs` | WinUI 3, on Windows | directly, through bindings of its own |
| `headless.rs` | none, for tests | keeps the tree in memory |

Each file starts with a table of which element becomes which view. Each backend also implements the `Platform` trait (`platform.rs`) for everything that is not a view: navigation, sheets, timers, network, dialogs, storage and the clipboard.

A backend is compiled only for its own target, so `cargo test` on a computer does not see mistakes in the others. `scripts/check.sh` checks them all.

`gtk.rs` has its parts in `gtk/`: `boxes.rs` is the container that places its children by the rules of `layout.rs`, `elements.rs` has a function `build_…` for each element, `screens.rs` has `Stack`, `Tabs`, sheets and dialogs, `lists.rs` the `List`, `net.rs` the requests. It is one program like the others: the main loop of GLib runs on the main thread, and GTK calls the closure of a `Button` there. Nothing goes to another process, and nothing is written as text between a view and the app.

The native half of a module is Rust there too, in `modules/<name>/gtk/mod.rs`. `#[native_module(…, gtk = gtk)]` names it (an app writes `gtk` alone and has the file in its folder `gtk/`), and a call goes to the function of the same name with the values as they are, not as JSON.

`windows.rs` has its parts in `windows/`, and `bindings.rs` there declares the functions of Windows and WinUI that it calls. `scripts/windows-bindings` makes that file with `windows-bindgen` from the descriptions that come with the Windows App Runtime: write a class or a function into `filter.txt`, run the program, and commit both. A crate with bindings for all of WinUI would be seventy times as large, and the one there is, `winio-winui3`, lacks what elements need, such as the theme of a view. WinUI wants handlers that are `Send`, so they capture nothing and find the app in `thread_local!`s. An element without code yet stands under `missing!` in `elements.rs`. Children get their size while their container is measured, never while it is arranged: after that WinUI lays out the whole window again, and ends an app that needs it too often. `scripts/windows.sh` runs `tests/windows.rs` and `tests/windows_app.rs`, which work a real window as a screen reader does; `cargo test` with `-- --show` leaves it open. The Rust for `x86_64-pc-windows-gnu` is enough to build it, without Visual Studio.

macOS has no backend of its own: `ios.rs` is compiled for `aarch64-apple-ios-macabi`, where `target_os` is `ios` and `target_abi` is `macabi`, and `ios/mac.rs` does what only a computer needs, such as the window and its keys. In code for both, `ON_MAC` or `cfg(target_abi = "macabi")` tells them apart. The command makes the same Xcode project with other settings (`Project::for_mac`); `mac.rs` starts the app and makes the image. In a module, a Swift file in `mac/` takes the place of the one with the same name in `ios/`, and `[mac.entitlements]` in `module.toml` names what the sandbox has to allow. `scripts/mac.sh` runs the app in `tests/mac`, which clicks, types and looks at itself in a transparent window.

## A server and an app are separate builds

A phone and a browser have a target of their own, and the target chooses the backend. An app for Linux and a server on Linux have the same one, and so it is on Windows, so a switch tells them apart:

```bash
RUSTFLAGS="--cfg uxide_gtk" cargo build       # on Windows: --cfg uxide_windows
```

| Build | Views | Feature `server` |
|---|---|---|
| with `--cfg uxide_gtk` | GTK 4; an error of the compiler on anything but Linux | an error of the compiler |
| with `--cfg uxide_windows` | WinUI 3; an error of the compiler on anything but Windows | an error of the compiler |
| without them | none: tests with `headless`, tools, a server | as you like |

This holds also when both run on one computer: build them one after the other, and let the app talk to its server over the network, as a phone does. `cargo test` and a server never need GTK or WinUI.

The switch is a `cfg` and not a Cargo feature because Cargo adds up the features of everything in a build: one crate that turns a feature on would turn it on for a server beside it. Only who starts the build sets the `cfg`; `uxide run gtk` and `uxide build gtk` do. `RUSTFLAGS` in the environment replaces flags in `.cargo/config.toml`, it does not add to them. The switch changes the flags of all crates, so give these builds a folder of their own with `CARGO_TARGET_DIR`.

Each target has a switch of its own; macOS needs none, because Rust has a target for it. Code for both names both: `any(uxide_gtk, uxide_windows)`. Code that belongs to a server and must not get into an app asks for it together with the targets of phones and browsers:

```rust,ignore (a part of a file)
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
```

- The same condition works in `Cargo.toml`, in `[target.'cfg(…)'.dependencies]`, also for the crates that only the server of an app needs.
- A macro must not write these names into the code of an app: the compiler warns there about names that it does not know. Let the macro call a `macro_rules!` of `uxide` that is defined in two ways, one for each case. Then `uxide` decides, and its `Cargo.toml` knows the names.
- An app that uses them itself adds `unexpected_cfgs = { level = "warn", check-cfg = ["cfg(uxide_gtk)", "cfg(uxide_windows)"] }` under `[lints.rust]`.

`scripts/gtk.sh` checks all of this and clicks through two apps in real windows: `gtk.rs` in `crates/uxide/tests/` is about threads, errors and the window, `gtk_app.rs` about everything else. It needs `apt install libgtk-4-dev libsoup-3.0-dev xvfb dbus`. To try one by hand:

```bash
RUSTFLAGS="--cfg uxide_gtk" CARGO_TARGET_DIR=target/gtk cargo test -p uxide --test gtk -- --show
```

## The command

Modules that come with Uxide have a folder each in [`modules/`](https://github.com/k18k/uxide/tree/main/modules), with their Rust and their native code. They are a part of the package `uxide`, and the command reads the native code from there, so it always fits the version that the app uses. The first line of a file, `// For: …`, names the modules that need it. A build includes a file if one of these names is in the compiled Rust code. On iOS `build-rust.sh` decides that, elsewhere `template::modules::used`.

`uxide run` and `uxide build` read `uxide.toml` (`project.rs`), fill in the templates (`template.rs`, `templates/`), make the icons (`icons.rs`) and write a complete Xcode, Gradle or web project to `target/uxide/`. Then they call `cargo` and the platform's own tools (`ios.rs`, `android.rs`, `web.rs`). For Linux (`gtk.rs`) the project is a small program around the library of the app.

The generated projects are not meant to be edited. What an app may need to change belongs in `uxide.toml`.

**Hot reload** (`uxide run … --hot`) builds the framework as a shared library that stays loaded and holds the state. Only the app's code is built and loaded again. That is why `uxide` has the crate type `dylib` next to `rlib`. On Linux a small program without the framework loads both. In a browser nothing can stay loaded, so `hot::save` writes the state as JSON into the storage of the tab, and the page that loads next takes it over with `hot::resume`.

## Patches

An app with the feature `patchable` has its marked components twice: compiled, for the web and for `--hot`, and in a package for `wasm32-wasip1` that `wasmi` runs. The code is in `crates/uxide/src/patches/`.

- `package/` is the platform inside of a package. It has no views: it writes down what changes, and sends that as one message. `base/` in the app reads the message and calls the same builder methods that `ux!` calls, so the four backends know nothing of packages.
- `protocol.rs` has the messages. A test there fails when they change: raise `VERSION`, because apps in the stores speak the old one.
- `base/door.rs` is the only way in and out of the interpreter. A package reaches nothing that is not a message of the protocol.
- `base/keeper.rs` chooses which version runs and takes back one that fails, `base/fetch.rs` loads new ones, and `modules/patches/` checks their signatures with the system's own code.
- `crates/uxide-cli/src/patch.rs` builds packages and compares them with `patches.lock`. To learn the types of the properties it builds the app for this computer, loads it and asks it.

`uxide run --preview` makes one package of the whole app: with `UXIDE_PREVIEW` set, `#[uxide::main]` gives the package a component called `__app`. `crates/uxide-cli/src/preview.rs` serves it, and the app in `crates/uxide-cli/templates/preview/` shows it with `Base::preview`. The router of the app around it keeps the addresses and asks the package to open one. New code gets the signals of the old one as JSON, as in a browser. `src/modules.txt` of that app names every module that it takes along; a test of the command says when it is out of date.

`tests/patches/` runs the same screens and a whole app compiled and from a package, and compares the two. It tests Uxide Preview too, with a computer that the test plays.

## The documentation

`mdbook build docs` makes the site, and `python3 scripts/docs.py docs/book` adds what programs read: `llms.txt`, `llms-full.txt`, each page as Markdown next to its HTML, and `sitemap.xml`. All of it is made from `docs/src`, so there is nothing to keep up to date by hand. The first sentence of a page is its description in `llms.txt`: let it say what the page is for. Without mdBook, `python3 scripts/docs.py` checks the links between the pages.

The Rust blocks run as tests of `uxide`. The pages are listed at `pages!` in `crates/uxide/src/lib.rs`, and a test fails if one is missing there. A block that cannot run says why behind `ignore`: `rust,ignore (needs the crate tokio)`. A line that begins with `# ` is compiled and not shown.

Beside what came after 0.1.0 stands its version, such as "Since 0.2". For what no release has yet, write the words that the [release](releasing.md#prepare) looks for.

Some tools look for `llms.txt` and `robots.txt` only at the root of a domain. The site lives under `/uxide/`, so they do not find them there. When it moves to a domain of its own, change `SITE` in `scripts/docs.py` and `site-url` in `docs/book.toml`.

## Where to change what

**A property on an existing element**

1. `view.rs`: the field, and the methods `name` and, if it can be reactive, `name_with`.
2. `ios.rs`, `android.rs`, `web.rs`, `gtk/`, `headless.rs`: apply it. On Android it may also need a line in `templates/android/app/src/main/java/dev/uxide/Bridge.kt`.
3. A test in `crates/uxide/src/lib.rs`.

**A new element**

1. `view.rs`: the type, its builder methods, `IntoView`, a `Node` variant, and its name and frame in `impl Node`.
2. `crates/uxide-macros/src/lib.rs`: its name in the list of built-in elements. Without it, `ux!` takes the element for a component.
3. `lib.rs`: export it and add it to the prelude.
4. The five backends, and the table at the top of each. In `ios.rs`, `android.rs`, `web.rs` and `gtk/` that is a function `build_…`, with a line in `late.rs`. Do not call it from anywhere else: that is what keeps it out of apps without the element, and `scripts/size.sh` checks it. In `gtk.rs` a line under `missing!` is enough for now.

**A new platform function**, such as the clipboard

1. `platform.rs`: a method on `Platform` and the public function that calls it.
2. The implementation in the five backends.
3. `lib.rs`: export it.

**A new key in `uxide.toml`**

1. `crates/uxide-cli/src/project.rs`: read it. An unknown key is an error.
2. The template that uses it, and the platform's file that fills the template in.
3. The page about `uxide.toml` in `docs/src/reference/config.md`.
