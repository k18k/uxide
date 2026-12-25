# Changelog

The three crates `uxide`, `uxide-macros` and `uxide-cli` share one version. Before 1.0, a new minor version (0.x) may change the API.

## 0.1.0 (unreleased)

The first release.

- `uxide`: signals bound directly to native views, the built-in elements, navigation, queries and mutations, context, theme, and backends for iOS (UIKit), Android (Android views), the web (DOM) and tests without a screen (`headless`).
- A [documentation site](https://k18k.github.io/uxide/) with tested examples.
- `skills/uxide`: a skill for coding agents, and an `AGENTS.md` in every new app.
- One app for phones and computers: `wide()`, `window_size()`, `Tabs` that become a sidebar, and `if` at the root of `ux!` for two different layouts.
- Addresses for screens with `#[derive(Route)]`, `routes` and `go`: links that open the app, and the browser's address bar, back and forward.
- Native modules: `#[native_module]` calls Swift, Kotlin and JavaScript from Rust. The compiler asks for a fallback on platforms without the module, and `uxide check` compiles for every platform in `app.platforms`.
- Photos, the camera and files (`pick_photo`, `take_photo`, `pick_file`), forms with files (`send_form`), `Secrets`, `Notifications` and `app_active`.
- `Image` has `alt`, `on_load` and `on_error`.
- `Layers` puts elements on top of each other. `offset_x`, `offset_y`, `scale`, `rotate`, `animate` and `appear` move them.
- A `key` in a `for` keeps the rows of items that did not change.
- `open_inspector()` shows the signals of a debug build.
- `uxide-macros`: `ux!`, `#[component]` and `#[uxide::main]`.
- `examples/`: `gallery`, `weather` and `tour`.
- `uxide-cli`: `uxide new`, `run`, `build` and `open`; projects generated from `uxide.toml`; `--watch` on every platform and `--hot` in the iOS simulator.
