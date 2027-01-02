# Linux

This page shows how an app becomes a program for Linux, with the widgets of GTK 4. Since 0.5. What every app in a window has stands in [Apps in a window](window.md).

<img src="../images/gallery-gtk.jpg" alt="The gallery example in a window on Linux">

The target is called `gtk`, after its toolkit: in commands, in `uxide.toml` and in the lists of components and modules.

An app for Linux is built on Linux. It needs two libraries for developers:

```bash
sudo apt install pkg-config libgtk-4-dev libsoup-3.0-dev   # Ubuntu, Debian
sudo dnf install gtk4-devel libsoup3-devel                 # Fedora
sudo pacman -S gtk4 libsoup3                               # Arch
```

Then, in the folder of your app:

```bash
uxide run gtk
uxide run gtk --watch   # builds and starts again after every saved change
uxide run gtk --hot     # loads the change into the running app, which keeps its state
```

GTK 4.6 or later is enough, which Ubuntu has since 22.04.

The app has to say that it is for Linux too, in [the list of its platforms](targets.md#the-platforms-of-an-app):

```rust
# use uxide::prelude::*;
# #[component]
# fn App() -> impl IntoView {
#     ux! { Text { "Hello" } }
# }
#[uxide::main(ios, android, web, gtk)]
fn main() {
    uxide::launch(App);
}
```

An app that has its [server](server.md#on-the-network) in the same crate keeps the feature `server` in a table of its own in `Cargo.toml`, as that page shows. A server and an app are separate builds.

Only on Linux:

- In a narrow window `Tabs` are a row below.
- `share` offers to copy the text, and a file that is shared asks where to save it: Linux has no sheet for sharing.
- The splash screen does nothing.
- A notification for later comes only if the app still runs then.

`storage` is a file in `~/.local/share/<id>`, the folder that `data_dir()` returns. `Secrets` are in the keyring of the desktop, such as GNOME Keyring or KWallet.

## Ship it for Linux

```bash
uxide build gtk                       # for the processor of this computer
uxide build gtk --arch x86_64,aarch64 # or all
```

makes an optimized program for each processor, and packages of it in `target/uxide/<app>/gtk-release`:

| | For | Installed with |
|---|---|---|
| `.deb` | Debian, Ubuntu, Mint | `sudo apt install ./<file>` |
| `.rpm` | Fedora, openSUSE | `sudo dnf install ./<file>`, `sudo zypper install ./<file>` |
| `.pkg.tar.gz` | Arch, Manjaro | `sudo pacman -U <file>` |
| `.tar.gz` | others | unpack it into `/usr/local`, or into `~/.local` for one user |
| `flatpak/<processor>/` | nearly every system | `flatpak-builder --user --install --force-clean build <id>.json` |

The packages name the libraries that the app needs, so the system installs them too. They can be made on any Linux: neither `dpkg` nor `rpmbuild` has to be there. They have no signature; a repository of your own adds it.

| `--arch` | |
|---|---|
| `x86_64` | Nearly all computers |
| `aarch64` | ARM with 64 bits: newer laptops, a Raspberry Pi from 3 on |
| `armv7` | ARM with 32 bits: older small computers |

`architectures` under [`[gtk]`](../reference/config.md#gtk) in `uxide.toml` chooses them for every build. This needs Clang, which builds for all of them:

```bash
sudo apt install clang lld pkg-config curl zstd   # Ubuntu, Debian
sudo dnf install clang lld pkgconf curl zstd      # Fedora
sudo pacman -S clang lld pkgconf curl zstd        # Arch
```

## Which systems it runs on

An app that is linked with the libraries of a new system does not start on an older one. So `uxide build gtk` links with those of Ubuntu 22.04, wherever you build. It downloads them once for each processor, about 50 MB, and keeps them in `~/.cache/uxide`. The app then runs on systems with glibc 2.35, GTK 4.6 and libsoup 3 or newer: Ubuntu 22.04, Debian 12, Fedora 36, and Arch and openSUSE Tumbleweed as they are today. Older ones, such as RHEL 9, need the Flatpak, and so do systems without glibc, such as Alpine.

Without Clang the app is built for this computer alone, with its own libraries, and the command says so.

Under [`[gtk]`](../reference/config.md#gtk) stands what shops show, and what a Flatpak may do. A `scheme` in `[app]` makes links like `myapp://order/7` open the installed app. The tests of Uxide install the packages in Ubuntu 22.04 and 24.04, Debian 12 and 13, Fedora, openSUSE Tumbleweed and Arch, and start an app there, on `x86_64` and, but for Arch, on `aarch64`. They build the Flatpak too. `armv7` is only built. Nobody has tried the program on a real desktop with a graphics card yet: tell us [what you find](https://github.com/k18k/uxide/issues/140).

## Widgets of your own

A component without a body, for `gtk` alone, is a widget of GTK:

```rust,ignore (its code is in another file)
#[component(gtk)]
fn Level(value: Signal<f64>) -> impl IntoView;
```

Its code is in `gtk/level.rs`, beside `src/`. Only an app for Linux contains it. A function `widget` takes the properties and returns the widget, and an `effect` in it follows your signals:

```rust,ignore (its code is in another file)
use uxide::gtk::gtk4::{self, prelude::*};
use uxide::prelude::*;

pub fn widget(value: Signal<f64>) -> gtk4::LevelBar {
    let bar = gtk4::LevelBar::new();
    let shown = bar.clone();
    effect(move || shown.set_value(value.get()));
    bar
}
```

`uxide::gtk::gtk4` is the crate [`gtk4`](https://docs.rs/gtk4) in the version that Uxide uses. On the other targets [`else`](targets.md) takes its place. The example `gallery` has stars that are made this way.

A [module](modules.md) with `gtk` in its list has its functions in such a file too, `gtk/printer.rs` for `Printer`. They take the arguments as they are, and at the end a `Reply` that hands the answer over:

```rust,ignore (its code is in another file)
#[native_module(ios, android, gtk)]
trait Printer {
    fn print(text: String) -> bool;
}

// gtk/printer.rs
pub fn print(text: String, reply: uxide::module::Reply<bool>) {
    reply(!text.is_empty());
}
```

A function that returns `Events<T>` calls its `Reply<T>` for every value, and returns a `Box<dyn FnOnce()>` that stops it.

## Camera, films and pages

These use libraries that most desktops have. The app looks for them when it needs them, and says which one is missing:

| | Needs |
|---|---|
| `take_photo` | GStreamer. Without a camera the user chooses a photo |
| `Scanner` | GStreamer and ZBar (`libzbar0`), which reads no `datamatrix`, `pdf417` and `aztec` |
| `record_audio` | GStreamer. It makes a WebM file with Opus |
| `player`, `Video`, `play_sound` | GStreamer and its plugins for the format: `gstreamer1.0-plugins-good`, and `gstreamer1.0-libav` for H.264 and AAC |
| `keep_playing` | nothing more. The desktop shows the title, and media keys work (MPRIS) |
| `Location` | GeoClue |
| `sign_in` | the browser of the user. `redirect` is a link of the app, such as `notes://signed-in`, or `http://127.0.0.1/signed-in`: then the app listens there itself |
| `WebView` | WebKitGTK 6.0 (`libwebkitgtk-6.0-4`) |

Another camera or microphone is chosen with a description for GStreamer: `UXIDE_CAMERA="v4l2src device=/dev/video2"`, `UXIDE_MICROPHONE="pulsesrc device=…"`.

These are tested with a made-up camera, microphone, browser and place, and not with real devices.

## What is missing on Linux

- The compiler refuses `CallPicture`, `Lottie`, contacts, messages from a server, signing in with Apple and the question for a review, until you say [what takes their place](targets.md).
- Patches, encrypted databases and `uxide test` do not work on Linux yet, and `on_crash_report` hears only of panics.
