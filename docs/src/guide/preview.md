# Your app on a phone in a minute

This page shows how to see your app on a real phone from a QR code, without building it for that phone. Since the next version.

```bash
uxide run --preview
```

Scan the code with the app *Uxide Preview*, on a phone in the same network. Your app opens there with the real views of the phone: its tabs, its lists, its keyboard. Save a change, and the phone has it a few seconds later, with the same tab, the same texts in the fields and the same screens.

You need no Xcode and no Android Studio for this, once Uxide Preview is on the phone. It is also the way to reload changed code on an iPhone, where `--hot` does not work.

## Put Uxide Preview on your phone

It is not in the stores yet. Your computer builds it from what the `uxide` command contains:

```bash
uxide preview install android
```

```bash
uxide preview install ios
```

- Connect the phone with a cable. The first build takes some minutes, since the app has every module of Uxide.
- An iPhone needs a Mac with Xcode, and `team` under [`[ios]`](../reference/config.md) in the `uxide.toml` of your app, because an app on an iPhone has to be signed. Run the command in the folder of that app. A free Apple account will do; its signature lasts a week.
- Without an iPhone the app goes into a simulator, which has no camera. Hand the address over: `uxide preview install ios --env UXIDE_OPEN=http://192.168.1.2:4747/…/`.

After `uxide upgrade` run it once more: Uxide Preview shows only apps that were built with a version that fits. It says so when one does not.

## While it runs

- A small button at the edge of the screen leads out of your app. You can move it.
- Uxide Preview remembers your projects. The address of a project stays the same, as long as your computer keeps its own.
- If your code does not compile, the phone keeps the last version. A panic shows its message, and the next change starts your app again.
- An app with a [server](server.md#run-both) gets it too: `uxide run --preview` starts it, and addresses with `localhost` lead to your computer.
- `--port` takes another port than 4747. `--env` and `--variant` work as with every `run`.

Everyone in your network who knows the address can load your app while the command runs. A part of the address is random, so nobody finds it by trying.

## What is different

Your app arrives as a *package*, like a [patch](patches.md): WebAssembly that runs in an interpreter. That has limits:

- **Native code of your own** cannot come along: elements and modules in Swift or Kotlin, also those of other crates. A box with the name stands in the place of such an element, and a call of such a module fails. All modules of Uxide are there, except for messages from a server and signing in with Apple, which need an account.
- **It is slower** than your real app where Rust computes a lot. Do not measure speed there.
- `background` runs its work on the main thread, and `data_dir()` and `cache_dir()` are `None`.
- The name, the icon, the permissions and their texts are those of Uxide Preview. Fonts and everything else that `uxide.toml` puts into an app are missing. The files of `assets` come from your computer.
- `Secrets`, `Database` and files are shared by all apps that you look at. `storage` is not.
- `cfg(target_arch = "wasm32")` is true in a package. Where you mean a browser, write `cfg(all(target_arch = "wasm32", not(target_os = "wasi")))`. A crate that needs threads or C code may not compile.

Before you ship, try the app itself with [`uxide run`](../reference/commands.md).
