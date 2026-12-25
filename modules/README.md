# Modules

Code for the parts of a phone that need Swift, Kotlin or JavaScript: the camera, notifications, a database. An app contains the native half of a module, with its permissions, only if it calls it.

## In `uxide`

These come with the framework. Each folder has everything of one module:

| | |
|---|---|
| `mod.rs` | The Rust half, `uxide::camera` for `camera/`. The prelude has its usual names too |
| `ios/`, `android/`, `web/` | The native halves. The first line of a file, `// For: …`, names the modules that need it |
| `module.toml` | Permissions, entries in the Android manifest and texts for `Info.plist`, if it needs any |

To add one, make the folder and name it in `crates/uxide/src/lib.rs`. `uxide run` finds the rest.

## As crates

A folder `uxide-…` is a crate with a version of its own, for what fewer apps need: `cargo add uxide-location`. The guide lists [them and those of others](https://k18k.github.io/uxide/guide/catalogue.html), and `uxide new --module` starts one of yours.
