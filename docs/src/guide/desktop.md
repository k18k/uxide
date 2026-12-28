# Desktop apps

This page shows how the same app becomes a program for Linux, with the widgets of GTK 4. Since the next version. Windows and macOS [come later](https://github.com/k18k/uxide/issues/138).

The components stay as they are. Each element becomes a widget of the system, and a click calls your closure directly: there is no browser and no second process in it.

## Try it

An app for Linux is built on Linux. It needs two libraries for developers:

```bash
sudo apt install pkg-config libgtk-4-dev libsoup-3.0-dev   # Ubuntu, Debian
sudo dnf install gtk4-devel libsoup3-devel                 # Fedora
sudo pacman -S gtk4 libsoup3                               # Arch
```

Then, in the folder of your app:

```bash
uxide run linux
uxide run linux --watch   # builds and starts again after every saved change
```

GTK 4.6 or later is enough, which Ubuntu has since 22.04.

To make `uxide check` compile for Linux too, and to build an app to ship, add it to the platforms in `uxide.toml`:

```toml
[app]
platforms = ["ios", "android", "web", "linux"]
```

An app that has its [server](server.md#on-the-network) in the same crate keeps the feature `server` in a table of its own in `Cargo.toml`, as that page shows. A server and a desktop app are separate builds.

## What is different on a computer

- `Tabs` are a list at the side of a wide window and a row below in a narrow one. `wide()` [follows the window](wide.md).
- A pushed screen has an arrow back. `Alt+Left`, `Escape` and the side button of a mouse go back too.
- Nobody swipes with a mouse. In a `List` the right button offers what `on_swipe` and `on_move` do, and a row can be dragged. A long press works, and so does `context_menu` with the right button.
- `share` offers to copy the text, and a file that is shared asks where to save it: a desktop has no sheet for sharing.
- `haptic`, `lock_orientation` and the splash screen do nothing.
- `shortcut` and `on_key` hear a key while the window is in front. [Keys](keys.md) has more.
- A notification for later comes only if the app still runs then.

`storage` is a file in `~/.local/share/<id>`, the folder that `data_dir()` returns. `Secrets` are in the keyring of the desktop, such as GNOME Keyring or KWallet.

## Ship it

```bash
uxide build linux
```

makes an optimized program and puts everything into `target/uxide/<app>/linux-release`:

| | |
|---|---|
| `app/` | The program with its files, icons, entry in the menu and description, in the folders where Linux looks for them |
| `<id>-<version>-<processor>.tar.gz` | The same as an archive: unpack it into `/usr/local`, or into `~/.local` for one user |
| `<id>.json` | A manifest that `flatpak-builder` makes a Flatpak from |

The program uses GTK and libsoup of the computer it runs on, so build it on the oldest system that you want to support, or ship a Flatpak, which brings its own. Under [`[linux]`](../reference/config.md#linux) in `uxide.toml` stands what shops show, and what a Flatpak may do. A `scheme` in `[app]` makes links like `myapp://order/7` open the installed app.

A Flatpak that is built like this has not been tried yet, and neither was the program on a real desktop with a graphics card: tell us [what you find](https://github.com/k18k/uxide/issues/140).

## Widgets of your own

`Native` takes a closure that makes a widget of GTK. It is Rust like the rest, so it can use your signals. `uxide::linux::gtk4` is the crate [`gtk4`](https://docs.rs/gtk4) in the version that Uxide uses. What stands in `on_linux!` is left out of the builds for phones and browsers, which have no GTK:

```rust
use uxide::prelude::*;

fn level(value: Signal<f64>) -> Native {
    let level = Native::new("Level").swift("Level").kotlin("modules.Level").value(value);
    uxide::on_linux! {
        let level = level.linux(move || {
            use uxide::linux::gtk4::{self, prelude::*};
            let bar = gtk4::LevelBar::new();
            let shown = bar.clone();
            effect(move || shown.set_value(value.get()));
            bar.upcast()
        });
    }
    level
}
```

A [module](modules.md) names the Rust functions for Linux in the same way. They take the arguments as they are, and at the end a `Reply` that hands the answer over:

```rust
use uxide::prelude::*;

#[native_module(ios, android, linux = printer)]
trait Printer {
    fn print(text: String) -> bool;
}

uxide::on_linux! {
    mod printer {
        pub fn print(text: String, reply: uxide::module::Reply<bool>) {
            reply(!text.is_empty());
        }
    }
}
```

A function that returns `Events<T>` calls its `Reply<T>` for every value, and returns a `Box<dyn FnOnce()>` that stops it.

## What is not there

These modules have no code for Linux yet: `camera`, `scanning`, `recording`, `media`, `location`, `web_view`, `calls`, `sign_in`, `lottie`, `crashes`, `patches`, encrypted databases and `uxide test`.
