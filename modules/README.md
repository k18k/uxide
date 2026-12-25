# Modules

Code for the parts of a phone that need Swift, Kotlin or JavaScript: the camera, notifications, a database. An app contains the native half of a module, with its permissions, only if it calls it.

Every module that Uxide itself offers is a folder here and a part of the crate `uxide`. None is a crate of its own: a module costs nothing in an app that does not call it, so there is nothing to gain from more versions and more packages.

| | |
|---|---|
| `mod.rs` | The Rust half, `uxide::camera` for `camera/`. The prelude has the names that most apps need |
| `ios/`, `android/`, `web/` | The native halves. The first line of a file, `// For: …`, names the modules that need it |
| `module.toml` | Permissions, entries in the Android manifest and texts for `Info.plist`, if it needs any |

To add one, make the folder and name it in `crates/uxide/src/lib.rs`. `uxide run` finds the rest.

Other people write modules as [crates of their own](https://k18k.github.io/uxide/guide/catalogue.html): `uxide new --module` starts one.
