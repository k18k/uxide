# <picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/k18k/uxide/main/assets/logo/uxide-logo-color-on-dark.svg"><img src="https://raw.githubusercontent.com/k18k/uxide/main/assets/logo/uxide-logo-color-on-light.svg" alt="Uxide" height="64"></picture>

[![CI](https://github.com/k18k/uxide/actions/workflows/ci.yml/badge.svg)](https://github.com/k18k/uxide/actions/workflows/ci.yml)
[![Documentation](https://img.shields.io/badge/docs-k18k.github.io%2Fuxide-d9480f)](https://k18k.github.io/uxide/)

Write an app once, in Rust, and run it with each platform's own views: UIKit on iOS, Android views on Android, the DOM in the browser, the controls of the Mac on macOS and GTK 4 on Linux.

| iOS | Android | Web |
|---|---|---|
| <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/src/images/gallery-ios.jpg" alt="The gallery example on iOS" height="480"> | <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/src/images/gallery-android.jpg" alt="The gallery example on Android" height="480"> | <img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/src/images/gallery-web.jpg" alt="The gallery example in a browser" height="480"> |

One source for all three: [examples/gallery](https://github.com/k18k/uxide/tree/main/examples/gallery).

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

**[Try it in your browser](https://uxide-playground.mwdentry.stream/)**: change this example and see it run, without installing anything.

- **Native views.** A component runs once. A signal is tied to the one view that shows it, with no virtual DOM and no diffing.
- **Only Rust to maintain.** The Xcode, Gradle and web projects are generated from one `uxide.toml`.
- **Batteries included.** Navigation, server data with a cache, themes with dark mode, long lists, storage, icons.
- **Phones and computers.** One code also makes apps for [macOS, Linux and Windows](https://k18k.github.io/uxide/guide/window.html). Tabs become a sidebar on a wide window, and one `if wide()` gives each its own layout with the same state.
- **A built-in RPC server.** One `async fn` is both sides: the app calls it like a function, and nothing of its body is in the app. [See below](https://github.com/k18k/uxide#the-server-built-in-rpc).
- **Tests without a device.** A plain `cargo test` clicks, types and answers requests.
- **Open to native code.** Add your own element in Swift, Kotlin and JavaScript, or in Rust.

## Start

With Rust 1.88 or newer:

```bash
cargo install uxide-cli
```

```bash
uxide new my-app
```

```bash
cd my-app && uxide run web --watch
```

`uxide run ios --hot` and `uxide run android --hot` work the same way, once Xcode or Android Studio is installed. [`uxide run --preview`](https://k18k.github.io/uxide/guide/preview.html) shows the app on your phone from a QR code.

## The server: built-in RPC

A procedure is one `async fn`, and the app calls it. Like tRPC, in Rust:

```rust,ignore
// The first argument says who may call: only somebody with a `Session`.
#[rpc::mutation]
pub async fn add(session: Session, text: String) -> rpc::Result<Note, AddError> {
    if text.is_empty() {
        return Err(AddError::Empty.into());
    }
    Ok(session.db.insert(&session.user, text).await?)
}

rpc::router! { notes: { list, add } }

// The app. Of the body above there is nothing in it.
let add = mutation(api::notes::add);
Button {
    disabled: add.is_running(),
    on_click: move || add.run(text.get()).then(|result| match result {
        Ok(_) => invalidate(api::notes::list),
        Err(rpc::Failed::Refused(AddError::Empty)) => alert("Not saved", "Write something"),
        Err(other) => alert("Not saved", &other),
    }),
    "Save"
}

// The server.
uxide::server::run_blocking(api::router(App::connect()?), "127.0.0.1:8080")
```

`uxide new my-app --template server` starts such a project, and `uxide run` starts both. The [guide](https://k18k.github.io/uxide/guide/server.html) has who may call what, subscriptions and limits.

## PDF documents: uxpdf

The same idea for paper. [**uxpdf**](https://k18k.github.io/uxide/uxpdf/) makes invoices, reports and tickets from components, in an app, on a server, as a command or in the browser, with no browser or other program behind it.

<a href="https://k18k.github.io/uxide/uxpdf/templates.html"><img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/src/images/uxpdf-templates.jpg" alt="An invoice, a report with a chart and a résumé, made with uxpdf"></a>

**[Try it in your browser](https://k18k.github.io/uxide/uxpdf/playground/)**, without installing anything. It is a [crate of its own](https://crates.io/crates/uxpdf) that does not need Uxide.

## Documentation

**[k18k.github.io/uxide](https://k18k.github.io/uxide/)**

- [Get started](https://k18k.github.io/uxide/start.html): install, create an app, change it, test it
- [Tutorial](https://k18k.github.io/uxide/tutorial/index.html): a shopping list, from an empty folder to your phone. You know [React](https://k18k.github.io/uxide/guide/react.html), or have an [Expo app](https://k18k.github.io/uxide/guide/expo.html)?
- [Guide](https://k18k.github.io/uxide/guide/components.html): components, state, layout, screens, server data, shipping
- [Reference](https://k18k.github.io/uxide/reference/elements.html): every element, `uxide.toml`, the `uxide` command, the [Rust API](https://k18k.github.io/uxide/api/uxide/index.html)
- [Examples](https://github.com/k18k/uxide/tree/main/examples): complete apps
- [uxpdf](https://k18k.github.io/uxide/uxpdf/): PDF documents, with a [playground](https://k18k.github.io/uxide/uxpdf/playground/) and [templates](https://k18k.github.io/uxide/uxpdf/templates.html)
- [For coding agents](https://k18k.github.io/uxide/guide/agents.html): `npx skills add k18k/uxide`, or the documentation as text: [llms.txt](https://k18k.github.io/uxide/llms.txt), [all in one file](https://k18k.github.io/uxide/llms-full.txt)

## Status

Version 0.10: young, and the API may still change. It covers a typical app with lists, forms, tabs and a server behind it, and has run in simulators, emulators and browsers, not yet on physical phones. [What works where](https://k18k.github.io/uxide/reference/support.html) has every element and module for each platform, the [roadmap](https://github.com/k18k/uxide/blob/main/ROADMAP.md) lists what is missing, the [changelog](https://github.com/k18k/uxide/blob/main/CHANGELOG.md) what changed.

## Contributing

[CONTRIBUTING.md](https://github.com/k18k/uxide/blob/main/CONTRIBUTING.md) explains how to set up the repository, and the [architecture page](https://k18k.github.io/uxide/contributing/architecture.html) how it works inside. Coding agents get their rules from [AGENTS.md](https://github.com/k18k/uxide/blob/main/AGENTS.md).

## License

MIT or Apache-2.0, at your option.
