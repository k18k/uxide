# Changelog

The three crates `kovar`, `kovar-macros` and `kovar-cli` share one version. Before 1.0, a new minor version (0.x) may change the API.

## 0.1.0 (unreleased)

The first release.

- `kovar`: signals bound directly to native views, the built-in elements, navigation, queries and mutations, context, theme, and backends for iOS (UIKit), Android (Android views), the web (DOM) and tests without a screen (`headless`).
- `kovar-macros`: `view!`, `#[component]` and `#[kovar::main]`.
- `examples/`: `gallery`, `weather` and `tour`.
- `kovar-cli`: `kovar new`, `run`, `build` and `open`; projects generated from `kovar.toml`; `--watch` on every platform and `--hot` in the iOS simulator.
