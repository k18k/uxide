# Shipping

Before the first release, set `name`, `id`, `version` and `icon` in [`uxide.toml`](../reference/config.md). The `id` cannot change once the app is in a store. Raise `build` with every upload.

## Web

```bash
uxide build web
```

The command prints a folder with a static site, and how large the code is. It builds for a small size; settings under `[profile.release]` in your `Cargo.toml` win. If `wasm-opt` is installed (a part of [binaryen](https://github.com/WebAssembly/binaryen)), it makes the code smaller still. Upload it to any static host. `uxide run web` is for development only.

## iOS

```bash
uxide build ios
```

This makes a release build for a device. It is signed if `team` is set under `[ios]`. To archive and upload the app, open the project in Xcode:

```bash
uxide open ios
```

## Android

```bash
uxide build android
```

This makes an unsigned APK for three processor types. Google Play wants a signed app bundle for new apps: open the project in Android Studio and use Build > Generate Signed App Bundle.

```bash
uxide open android
```

## Only what the app uses

The camera, notifications, the database and the other [modules of Uxide](device.md) go into an app only if its code calls them. The rest stays out, with its permissions and system libraries, and needs no setting. A build says what it left out:

```text
Not used by the app, so not in it: camera, database, dates, exports, files, notifications, photos, secrets, sockets, transfers
```

Uxide compiles your Rust code first and looks into the result for the names of the modules. The compiler has removed the calls that can never happen, so a function you wrote but never use does not count either. In the simulator, iOS apps contain all modules, because that builds faster.

Your own files in `ios/`, `android/` and `web/`, and those of a crate you add, are always included.

## Good to know

- The generated projects are written again on every run. Keep lasting changes in `uxide.toml`, not in Xcode or Android Studio.
- Uploading to the App Store and Google Play has not been tried with Uxide yet. If you do it, [tell us how it went](https://github.com/k18k/uxide/issues).
