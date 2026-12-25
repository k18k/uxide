# Get started

## Install

You need Rust 1.88 or newer, installed with [rustup](https://rustup.rs). Then install the `uxide` command:

```bash
cargo install uxide-cli
```

What else you need depends on the platform:

| Platform | Needs |
|---|---|
| Web | Nothing but Rust. No Node, no bundler. |
| iOS | A Mac with Xcode and an iOS simulator |
| Android | Android Studio with the NDK (SDK Tools > NDK), and an emulator or a connected device |

`uxide doctor` tells what is missing. Start with the web: it is the quickest to set up. Development happens on a Mac; other systems are untested beyond the unit tests.

## Create an app

```bash
uxide new my-app
```

```text
my-app/
  Cargo.toml
  uxide.toml         name, id, version, icon
  AGENTS.md          where coding agents find the documentation
  assets/icon.png
  src/lib.rs         the app
```

There are no `ios/`, `android/` or `web/` projects to maintain. Uxide generates them in `target/uxide/` on every run.

## Run it

Inside `my-app`:

```bash
uxide run web --watch
```

The app opens in the browser. Change a text in `src/lib.rs` and save: the page reloads with the change.

The other platforms work the same way:

```bash
uxide run ios --hot
```

```bash
uxide run android --watch
```

Or run all three at once:

```bash
uxide run all --watch
```

The first build takes longest. Missing Rust targets are installed on first use.

## Change it

Replace `App` in `src/lib.rs` with a greeting that follows what you type:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let name = signal(String::new());

    ux! {
        Stack {
            title: "Hello",
            View {
                padding: 24,
                gap: 16,
                TextInput { value: name, placeholder: "Your name" }
                if name.with(String::is_empty) {
                    Text { color: Color::SecondaryText, "Who are you?" }
                } else {
                    Text { font_size: 28, bold: true, "Hello, {name}!" }
                }
            }
        }
    }
}
```

## Test it

Tests need no simulator and no browser. Replace the test at the end of the file:

```rust
# use uxide::prelude::*;
# #[component]
# fn App() -> impl IntoView {
#     let name = signal(String::new());
#     ux! {
#         View {
#             TextInput { value: name, placeholder: "Your name" }
#             if name.with(String::is_empty) { Text { "Who are you?" } } else { Text { "Hello, {name}!" } }
#         }
#     }
# }
use uxide::headless::Headless;

let app = Headless::mount(App);
assert_eq!(app.texts(), ["Who are you?"]);
assert!(app.type_text("Your name", "Ada"));
assert_eq!(app.texts(), ["Hello, Ada!"]);
```

```bash
cargo test
```

## Where to go next

- [Components](guide/components.md) and [State](guide/state.md) explain the two ideas everything builds on.
- The [examples](https://github.com/k18k/uxide/tree/main/examples) are complete apps. `weather` is the shortest.
