# Working on Uxide

This file is about changing the framework itself. To build an app with it, use [skills/uxide/SKILL.md](skills/uxide/SKILL.md).

Instructions for coding agents. They are short on purpose; people should start with [CONTRIBUTING.md](CONTRIBUTING.md), and [the architecture page](docs/src/contributing/architecture.md) explains how the parts fit together.

Uxide is a Rust framework for iOS, Android, web, macOS, Linux and Windows apps with native views. A component runs once, signals are bound directly to single views, and there is no virtual DOM.

## Where things are

| Path | What it is |
|---|---|
| `crates/uxide/src/view.rs` | The elements and their properties |
| `crates/uxide/src/{ios,android,web,gtk,windows,headless}.rs` | One backend per platform; `headless` is for tests. macOS uses `ios.rs`, with what only a computer has in `ios/mac.rs` |
| `crates/uxide/src/gtk.rs` | Apps for Linux with GTK 4, only with `--cfg uxide_gtk`; `gtk/` has its parts. A server for Linux is [another build](docs/src/contributing/architecture.md#a-server-and-an-app-are-separate-builds) |
| `crates/uxide/src/windows.rs` | Apps for Windows with WinUI 3, only with `--cfg uxide_windows`; `windows/` has its parts. `bindings.rs` in it is generated: add to `scripts/windows-bindings/filter.txt` and run that program |
| `crates/uxide/src/layout.rs` | Where children of a container go, used on iOS. `BoxView.kt` and the styles in `web.rs` follow the same rules |
| `crates/uxide/src/platform.rs` | The `Platform` trait: navigation, network, storage, dialogs |
| `crates/uxide/src/{reactive,context,query,tasks,theme}.rs` | Signals and effects, context, server data, async code, theme |
| `crates/uxide/src/lib.rs` | Public exports, the prelude and the framework's tests |
| `crates/uxide-macros/src/lib.rs` | `ux!`, `#[component]`, `#[uxide::main]` |
| `crates/uxide-cli/src/` | The `uxide` command |
| `crates/uxide-cli/templates/` | The Xcode, Gradle and web projects it generates |
| `crates/uxpdf/`, `crates/uxpdf-macros/` | PDF documents as components: a project of its own that does not use `uxide`, with its own version. Its documentation is the mdBook in `crates/uxpdf/docs/`; its code blocks run as doctests, and `playground/` in it, which runs documents without a compiler, draws their pictures. A new element or property goes into `view.rs`, `playground/src/views.rs`, `playground/src/page.html` and the book |
| `crates/uxv/`, `crates/uxv-macros/` | One struct for JSON, its rules and its JSON Schema: a project of its own with its own version, without any dependency, also in the macro. Its documentation is its `README.md`, whose code blocks run as doctests. `tests/like_serde.rs` compares it with `serde_json` on random data |
| `modules/` | Everything with native code, a folder for each module: `camera`, `database`, `sockets` and others are a part of `uxide` (`uxide::camera`) and go into an app only if it calls them. A new module is a folder here, never a crate. See [its README](modules/README.md) |
| `Cargo.toml` | The package `uxide` and the workspace. The package is here so that it can contain `modules/` |
| `docs/support.toml` | What works where, for every element, module and command. `scripts/support.py` makes [the page](docs/src/reference/support.md) of it and fails when an element or a module has no row |
| `skills/uxide/SKILL.md` | What agents need to build apps; its Rust blocks run as doctests of `uxide` |
| `docs/src/` | The [documentation site](https://docs.uxide.dev/), an mdBook; Rust blocks of the listed pages run as doctests too. `scripts/docs.py` makes [llms.txt](https://docs.uxide.dev/llms.txt) and the Markdown of each page from it |
| `website/` | uxide.dev, plain HTML without a build. `scripts/website.py` checks it. Its code has to compile with the released version, not with `main`, and has to be the code of `demo-live`: the script compares them |
| `demo-live/` | The app that the tour of uxide.dev builds, a file for each step. `shots.sh` in it records the phones on the page, in the simulator and the emulator. See [its README](demo-live/README.md) |
| `hosting/` | What runs on uxide.dev, docs.uxide.dev, kitchen-sink.uxide.dev and playground.uxide.dev, and how the server takes new versions by itself. See [its README](hosting/README.md) |
| `examples/` | Complete apps |
| `demo/` | Scripts for screen recordings; not needed for development |
| `tests/` | Apps that check Uxide itself: `mac` in a window, `driver` with every step of `uxide test`, `rpc` with a server that must not get into the app, `patches` compiled and from a package and `native` with every module only to compile their Swift and Kotlin. What only a person with a device can try is in [`examples/kitchen-sink`](examples/kitchen-sink/README.md) |
| `bench/compare/` | The same app in Uxide and in Expo, and scripts that measure both. See [its page](docs/src/contributing/measurements.md) |

## Commands

```bash
cargo test -p uxide        # the framework, no device needed
scripts/check.sh           # what CI checks: format, Clippy for every platform, tests, docs
scripts/mac.sh             # on a Mac: an app that checks itself in an invisible window (check.sh runs it too)
scripts/native.sh          # a part of it on a Mac: compiles the Swift and Kotlin of every module, in about a minute
scripts/gtk.sh         # a part of it: the backend for Linux, in a real window; needs GTK 4 and libsoup
scripts/windows.sh         # the backend for Windows, in a real window; needs Windows 11, check.sh does not run it
```

Run `scripts/check.sh` before you call a change finished. A plain `cargo test` does not compile the iOS, Android, web and Linux backends.

`cargo app run ios|android|web`, from an example's folder, starts a simulator, an emulator or a server that keeps running. Do that only when asked to.

## Rules

- A change to an element, a property, a module, a platform API or a command updates [`docs/support.toml`](docs/support.toml) in the same commit: is it there on each target, how was it tried, and why is a gap a gap. A new row gets a card in `examples/kitchen-sink`, and a test fails without one. Then run `python3 scripts/support.py`. A state is what somebody has seen, not what should work. Only a person fills in `device`.
- A change to an element or a property covers all backends, or says in that table where it is missing.
- Never rebuild or diff views. A reactive property gets one effect that sets one native property.
- Wrap every event handler and callback that runs app code in `platform::guard`, so that a panic shows a message instead of closing the app.
- An app contains only what it uses. Code of an element is named only in `late.rs`; `scripts/size.sh` fails when the smallest app contains more.
- Test behavior with `Headless` in `crates/uxide/src/lib.rs`. Test names are sentences: `a_click_updates_only_the_text_bound_to_the_signal`.
- Give each new `unsafe` block a `// SAFETY:` comment.
- Do not edit `target/uxide/`: it is generated. Change `crates/uxide-cli/templates/`.
- `examples/gallery/src/lib.rs` and `demo/gallery/app.rs` hold the same app; change both, then run `python3 demo/make-steps.py gallery`.
- Links in `README.md` are absolute, because crates.io shows it too.
- Ask before adding a dependency. `deny.toml` lists the allowed licenses and sources.
- In workflows, pin every action to a full commit hash, with its version in a comment; GitHub refuses others.
- Do not publish crates, push tags or change the version unless asked to. See [the release steps](docs/src/contributing/releasing.md).
- When users will notice a change, add a line to `CHANGELOG.md` and update `docs/src/`, `docs/support.toml`, `ROADMAP.md` and `skills/uxide/SKILL.md`. `README.md` stays short: details go into the documentation.
- Say what you did not test. Simulators and emulators do not count as phones.

## How to decide

When two ways of doing something, or two pieces of code that conflict, exclude each other, the one wins that is better in this order:

1. for the people who use the app: speed, few bugs, and a UI that feels right on their device
2. for developers who build with Uxide: less to write, clear errors
3. technical correctness
4. other good patterns

A later point never outweighs an earlier one. Say in the commit or the pull request what you have chosen and why.

Who decides:

- **The owner** decides what people see of Uxide: which features there are, what the public API looks like and how it feels to build with it. A new feature starts after their yes. Show them the API when it is new or differs from what the issue says.
- **Whoever develops** decides the rest without asking: how it is built, in which order, and when a pull request is merged, which is only after every check is green. Fixing a bug needs no permission.

Until version 1.0 the API may change freely. When there is a better shape, change it and take the old one out: no second way beside it, no deprecated names, no code for old versions. Apps adapt when they update. What they could do before, they can still do after it: a change of the API never takes a feature away. Say in `CHANGELOG.md` what people have to change.

The [principles](ROADMAP.md#principles) say what fits into Uxide and what does not.

Code, comments and docs are in plain English. Comments explain why, not what.
