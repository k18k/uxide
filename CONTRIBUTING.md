# Contributing

Thank you for looking at Uxide. It is at version 0.10, so the API still moves and early feedback counts.

- **A bug or an idea:** open an [issue](https://github.com/k18k/uxide/issues).
- **A small fix:** open a pull request directly.
- **A new element, API or dependency:** open an issue first, so that we agree on the shape before you write the code. [ROADMAP.md](ROADMAP.md) lists what is missing, and [What works where](https://k18k.github.io/uxide/reference/support.html) the gaps of single platforms.
- **A security problem:** see [SECURITY.md](SECURITY.md).

## Set up

You need Rust 1.88 or newer, installed with [rustup](https://rustup.rs). That is enough for the framework, its tests and the web.

```bash
git clone https://github.com/k18k/uxide && cd uxide
```

```bash
cargo test --workspace
```

To see your change in an app, run an example. `cargo app` is the `uxide` command, built from this checkout:

```bash
cd examples/weather && cargo app run web --watch
```

iOS needs a Mac with Xcode, and Android needs Android Studio with the NDK. You do not need all of them: say in the pull request which platforms you tried.

## Find your way around

[Architecture](docs/src/contributing/architecture.md) follows a click from the native button to the changed label, and lists the files to touch for a new property, element or platform function. [AGENTS.md](AGENTS.md) holds the same rules in short form for coding agents.

A new module from Uxide, such as one for a sensor, is a folder in [`modules/`](modules/README.md), never a crate: an app that does not call it does not contain it. A module of your own can live in a crate of yours, see [Crates with native code](https://k18k.github.io/uxide/guide/catalogue.html).

## Before you open a pull request

```bash
scripts/check.sh
```

It checks what CI checks: formatting, Clippy for every platform, tests and docs. The iOS part runs only on a Mac. The backend for Linux is checked where GTK 4 is installed (`apt install libgtk-4-dev libsoup-3.0-dev xvfb dbus`), and the script says when it leaves that out. CI also builds with Rust 1.88, packages the crates and creates a new app.

- Add a test. The `headless` backend can click, type and answer requests without a device.
- When users will notice the change, add a line to `CHANGELOG.md` and update the documentation in `docs/src/`, `ROADMAP.md` and, for a change to the API, `skills/uxide/SKILL.md`.
- When an element, a property, a module, a platform API or a command works on another platform than before, or was tried in another way, change its row in [`docs/support.toml`](docs/support.toml) in the same pull request and run `python3 scripts/support.py`. People trust [this table](https://k18k.github.io/uxide/reference/support.html), so it must not fall behind. Have you run something on a real phone? That is worth a pull request of its own.
- Keep a pull request to one topic.

Pull requests written with the help of an AI tool are welcome. You are responsible for the change: read it, run it, and be able to explain it.

## Documentation

The [documentation site](https://k18k.github.io/uxide/) is built from `docs/src/` with [mdBook](https://rust-lang.github.io/mdBook/) and goes online with every push to `main`. Its Rust examples run with `cargo test`; a new page needs a line in `docs/src/SUMMARY.md` and, for that, in `crates/uxide/src/lib.rs`. To see it while you write:

```bash
mdbook serve docs --open
```

## License

Uxide is available under MIT or Apache-2.0, at the user's option. Unless you say otherwise, what you contribute is licensed the same way, without further conditions.
