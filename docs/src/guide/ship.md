# Shipping

This page shows how to build an app for release, sign it, and upload it to the App Store, Google Play or a web host.

Before the first release, set `name`, `id`, `version` and `icon` in [`uxide.toml`](../reference/config.md). The `id` cannot change once the app is in a store. Raise `build` with every upload.

## Web

```bash
uxide build web
```

The command prints a folder with a static site, and how large the code is. It builds for a small size; settings under `[profile.release]` in your `Cargo.toml` win. If `wasm-opt` is installed (a part of [binaryen](https://github.com/WebAssembly/binaryen)), it makes the code smaller still. Upload it to any static host; [Hosting a web app](hosting.md) says what to set there. `uxide run web` is for development only.

## iOS

```bash
uxide build ios --archive    # signed for the App Store
uxide submit ios             # uploads it to TestFlight
```

Since 0.1.2: `--archive`, `--bundle` and `uxide submit`.

No iPhone has to be registered for the team: since 0.9 the archive then goes without a signature for developers, and only the file for the App Store gets one.

Set `team` under `[ios]` to the id of your team in the [Apple Developer Program](https://developer.apple.com/programs/), and create the app in App Store Connect once. Xcode signs with the account that is signed in there. Without one, as in a [CI](ci.md), it uses a key of the App Store Connect API:

| Variable | |
|---|---|
| `UXIDE_APPLE_KEY` | The path of the `.p8` file |
| `UXIDE_APPLE_KEY_ID`, `UXIDE_APPLE_ISSUER` | The id of the key and of its issuer |

`uxide build ios` alone makes a release build for looking at it, also without a team. `uxide open ios` opens the project in Xcode for everything else.

### What Apple wants to know

An app in the App Store has a *privacy manifest*, `PrivacyInfo.xcprivacy`. It names the parts of the system that could tell devices apart, and why the app uses them. Uxide writes it for you: with what it uses itself, such as the storage and the clock, and with what the modules use that your app calls. Since 0.2.

A release build also looks into the finished app. If your own Swift code or a crate uses something on Apple's list, it says so, and you add [Apple's code for the reason](https://developer.apple.com/documentation/bundleresources/app-privacy-configuration/nsprivacyaccessedapitypes/nsprivacyaccessedapitype):

```toml
[ios.privacy.reasons]
DiskSpace = ["E174.1"]       # looks whether there is space for a download

[[ios.privacy.collected]]    # what the app learns about people and sends to you
type = "EmailAddress"
purposes = ["AppFunctionality"]
linked = true                # kept together with who they are
```

Only you know what your app sends to a server, so `collected` is empty until you fill it. App Store Connect asks for the same on a form.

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
| `UXIDE_KEYSTORE`, `UXIDE_KEY_ALIAS` | Another file and alias than `uxide.toml` names, for example in a CI. Since 0.5 |
| `UXIDE_GOOGLE_ACCOUNT` | The path of the JSON file of a [service account](ci.md#keys-for-google-play), for `submit` |

`uxide build android` alone makes an APK for three processor types, signed if there is a key. With `--arch arm64-v8a` it is only for the one that nearly every phone has: a third of the size and of the time. Since 0.10. The first bundle of a new app has to be uploaded by hand in the Play Console.

### Try a release build on a phone

```bash
uxide build android --test-key
```

makes `app-release-test.apk`: the optimized app, signed with the debug key of your computer. Copy it to the phone and open it there. No phone installs an APK without a signature. Since 0.5.

It is not for publishing. Android takes an update only with the key that has signed the installed app, so a phone that has your app from the store refuses the test build. **Do not remove the app to get around this: its data goes with it.** Give the test build an `id` of its own, with a [variant](variants.md), and both are there beside each other:

```toml
[variant.try]
id = "com.example.notes.try"
name = "Notes (try)"
```

```bash
uxide build android --test-key --variant try
```

**When your own key is lost**, nobody can make an update for the phones that have the app. If Google Play signs the app for you, which it does for every new one, it can take another upload key; an app that you give out yourself has to start again under a new `id`. So keep a copy of the file and its password in another place.

### Pages of 16 KB

Newer phones have memory pages of 16 KB instead of 4, and from February 2027 [Google Play refuses](https://developer.android.com/guide/practices/page-sizes) updates that do not work there. Uxide links your code for both, with every NDK it works with. A build also looks at the libraries that come with your Gradle dependencies and names those that are too old. Since 0.2.

Every upload needs a higher `build`. `uxide submit` says so before it uploads anything.

## Only what the app uses

The camera, notifications, the database and the other [modules of Uxide](device.md) go into an app only if its code calls them. The rest stays out, with its permissions and system libraries, and needs no setting. Since 0.1.2. A build says what it left out:

```text
Not used by the app, so not in it: camera, database, dates, exports, files, notifications, photos, secrets, sockets, transfers
```

Uxide compiles your Rust code first and looks into the result for the names of the modules. The compiler has removed the calls that can never happen, so a function you wrote but never use does not count either. In the simulator, iOS apps contain all modules, because that builds faster.

Your own files in `ios/`, `android/` and `web/`, and those of a crate you add, are always included.

## Good to know

- The generated projects are written again on every run. Keep lasting changes in `uxide.toml`, not in Xcode or Android Studio.
- One app built with Uxide has been sent to the App Store and to Google Play. On January 2, 2027 it was waiting for review; we write here how it went. If you send one, [tell us](https://github.com/k18k/uxide/issues/156) too.
- After the release: [a bug is live, what now?](after-release.md)
