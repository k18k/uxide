# Crates with native code

This page is the list of crates that bring native code for Uxide apps, and says how to make one. None are listed yet. Such a crate brings Swift, Kotlin and JavaScript along, with the permissions they need. An app only adds it with `cargo add`; there is no project file to change.

Everything that Uxide itself offers is in `uxide`, with one version and nothing to add: [photos, files, secrets and notifications](files.md), [permissions and Face ID](permissions.md), [location, contacts and calls](location.md), [a database](database.md), [dates](dates.md), [web pages](web-view.md), [WebSockets and downloads](network.md), [drawings](canvas.md). An app contains the native code of these only if it calls them. Crates are for what other people write.

[crates.io](https://crates.io/search?q=uxide) may know some that are not listed here. Where a crate does nothing on one of your platforms, the compiler asks for a [fallback](modules.md#platforms-without-the-module) before the app runs.

## Make one

```bash
uxide new --module uxide-pedometer
```

creates a crate with a working function on every platform, a test, and an app in `example` to try it. [Your own native code](modules.md) explains the parts.

- Call it `uxide-…`, so that people find it on [crates.io](https://crates.io/search?q=uxide).
- Say in its README on which platforms it works and what you tried it on.
- To have it listed here, open a pull request that adds a line to this page.
