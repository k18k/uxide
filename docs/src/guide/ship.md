# Shipping

Before the first release, set `name`, `id`, `version` and `icon` in [`uxide.toml`](../reference/config.md). The `id` cannot change once the app is in a store. Raise `build` with every upload.

## Web

```bash
uxide build web
```

The command prints a folder with a static site, and how large the code is. It builds for a small size; settings under `[profile.release]` in your `Cargo.toml` win. If `wasm-opt` is installed (a part of [binaryen](https://github.com/WebAssembly/binaryen)), it makes the code smaller still. Upload it to any static host. `uxide run web` is for development only.

## iOS

```bash
uxide build ios --archive    # signed for the App Store
uxide submit ios             # uploads it to TestFlight
```

Set `team` under `[ios]` to the id of your team in the [Apple Developer Program](https://developer.apple.com/programs/), and create the app in App Store Connect once. Xcode signs with the account that is signed in there. Without one, as in a [CI](ci.md), it uses a key of the App Store Connect API:

| Variable | |
|---|---|
| `UXIDE_APPLE_KEY` | The path of the `.p8` file |
| `UXIDE_APPLE_KEY_ID`, `UXIDE_APPLE_ISSUER` | The id of the key and of its issuer |

`uxide build ios` alone makes a release build for looking at it, also without a team. `uxide open ios` opens the project in Xcode for everything else.

## Android

```toml
[android.signing]
keystore = "release.jks"     # out of the repository
alias = "upload"
```

```bash
uxide build android --bundle    # a signed bundle for Google Play
uxide submit android            # to the internal track; --track production
```

[Make a key](ci.md#keys-for-google-play) once, and never lose it. The passwords come from the environment, and nothing writes them down:

| Variable | |
|---|---|
| `UXIDE_KEYSTORE_PASSWORD` | The password of the file |
| `UXIDE_KEY_PASSWORD` | That of the key, if it is another one |
| `UXIDE_GOOGLE_ACCOUNT` | The path of the JSON file of a [service account](ci.md#keys-for-google-play), for `submit` |

`uxide build android` alone makes an APK for three processor types, signed if there is a key. The first bundle of a new app has to be uploaded by hand in the Play Console.

Every upload needs a higher `build`. `uxide submit` says so before it uploads anything.

## Only what the app uses

The camera, notifications, the database and the other [modules of Uxide](device.md) go into an app only if its code calls them. The rest stays out, with its permissions and system libraries, and needs no setting. A build says what it left out:

```text
Not used by the app, so not in it: camera, database, dates, exports, files, notifications, photos, secrets, sockets, transfers
```

Uxide compiles your Rust code first and looks into the result for the names of the modules. The compiler has removed the calls that can never happen, so a function you wrote but never use does not count either. In the simulator, iOS apps contain all modules, because that builds faster.

Your own files in `ios/`, `android/` and `web/`, and those of a crate you add, are always included.

## Good to know

- The generated projects are written again on every run. Keep lasting changes in `uxide.toml`, not in Xcode or Android Studio.
- Uploading has not been tried with the real stores yet, for lack of accounts. If you do it, [tell us how it went](https://github.com/k18k/uxide/issues).
- After the release: [a bug is live, what now?](after-release.md)
