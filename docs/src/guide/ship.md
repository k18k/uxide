# Shipping

Before the first release, set `name`, `id`, `version` and `icon` in [`uxide.toml`](../reference/config.md). The `id` cannot change once the app is in a store. Raise `build` with every upload.

## Web

```bash
uxide build web
```

The command prints a folder with a static site. Upload it to any static host. `uxide run web` is for development only.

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

## Good to know

- The generated projects are written again on every run. Keep lasting changes in `uxide.toml`, not in Xcode or Android Studio.
- Uploading to the App Store and Google Play has not been tried with Uxide yet. If you do it, [tell us how it went](https://github.com/k18k/uxide/issues).
