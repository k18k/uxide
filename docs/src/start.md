# Get started

This page installs Uxide, creates an app, runs it in a browser, a simulator or an emulator, and tests it.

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
| macOS | A Mac with Xcode; see [macOS](guide/mac.md) |
| Linux | Linux with GTK 4 for developers; see [Linux](guide/gtk.md) |
| Windows | Windows 11 and nothing but Rust; see [Windows](guide/windows.md) |
| Android | Android Studio with the NDK (SDK Tools > NDK), Java 17 or newer, and an emulator or a connected device. The Java in Android Studio is enough: set `JAVA_HOME` to it. |

Start with the web: it is the quickest to set up. `uxide doctor` tells what is missing for the others. Since 0.1.2.

Development happens on a Mac. On Windows 11 the target `windows` was tried, and on Linux `gtk`; the others are untested there beyond the unit tests.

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

### A start with more screens

`uxide new my-app --template tabs` begins with more than a counter. Since 0.2.

| Template | |
|---|---|
| `tabs` | Two tabs. A list whose rows open, each with an address, and settings that stay |
| `sign-in` | A form that asks your server, a token in `Secrets`, and tabs that are there only after it |
| `server` | A list with search and details, and [its server in Rust](guide/server.md) in the same project: `uxide run` starts both |

All of them have tests. They are yours from the first line on: change what you like.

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
# #[uxide::main(ios, android, web)]
# fn main() { uxide::launch(App); }
#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn greets_by_name(app: Driver) {
        app.see("Who are you?").await;
        app.type_into("Your name", "Ada").await;
        app.see("Hello, Ada!").await;
    }
}
```

```bash
cargo test
```

`uxide test web`, `ios`, `android` or `mac` runs [the same test](guide/testing.md#the-same-test-on-real-views) with real touches. Tests can also look at one component alone:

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

## Where to go next

- The [tutorial](tutorial/index.md) builds a shopping list, step by step, from an empty folder to your phone.
- You know React? [Coming from React](guide/react.md) says what is the same and what is not.
- [Components](guide/components.md) and [State](guide/state.md) explain the two ideas everything builds on.
- [Your editor](guide/editor.md): completion, and formatting when you save.
- The [examples](https://github.com/k18k/uxide/tree/main/examples) are complete apps. `weather` is the shortest.
