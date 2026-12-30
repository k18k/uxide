# Modules

Code for the parts of a phone that need Swift, Kotlin or JavaScript: the camera, notifications, a database. An app contains the native half of a module, with its permissions, only if it calls it.

Every module that Uxide itself offers is a folder here and a part of the crate `uxide`. None is a crate of its own: a module costs nothing in an app that does not call it, so there is nothing to gain from more versions and more packages.

| | |
|---|---|
| `mod.rs` | The Rust half, `uxide::camera` for `camera/`, with other `.rs` files beside it if it is long. The prelude has the names that most apps need |
| `ios/`, `android/`, `web/` | The native halves. The Mac takes those of `ios/` when `mac` is in the list of `#[native_module]`; a file with the same name in `mac/` takes its place there. The first line of a file, `// For: …`, names the modules that need it. A service worker is a file of its own, `web/….worker.js` |
| `gtk/`, `windows/` | The native halves for Linux and Windows, in Rust |
| `module.toml` | Permissions, entries in the Android manifest, texts for `Info.plist`, and [reasons for Apple](https://k18k.github.io/uxide/guide/ship.html#what-apple-wants-to-know) (`[ios.privacy]`), if it needs any. A file that is built on a library of others names it under `[ios.packages]` and `[android.dependencies]`, in one exact version: the library goes into an app only together with that file, and if the app's `uxide.toml` names it too, in the version from there. `[ios.entitlements]` works the same way, and `[mac.entitlements]` for the sandbox on a Mac. A script in `web/` that is loaded later is named under `[web.files]`; the module writes its address as `"file:name.js"`. Mark the functions of its Rust half that are not generic `#[inline]`, or every debug build for iOS contains it |

To add one, make the folder and name it in `crates/uxide/src/lib.rs`. `uxide run` finds the rest.

Other people write modules as [crates of their own](https://k18k.github.io/uxide/guide/catalogue.html): `uxide new --module` starts one.
