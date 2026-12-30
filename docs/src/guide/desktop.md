# Desktop apps

This page shows how the same app becomes a program for [macOS](#macos), with the controls of the Mac, and for [Linux](#linux), with the widgets of GTK 4. Since 0.5. [Windows](#windows) is at its beginning.

The components stay as they are. Each element becomes a view of the system, and a click calls your closure directly: there is no browser and no second process in it.

## What is different on a computer

- `Tabs` are a list at the side of a wide window. `wide()` [follows the window](wide.md).
- A pushed screen has an arrow back, and keys go back too: `⌘[` on a Mac, `Alt+Left`, `Escape` and the side button of a mouse on Linux. `Escape` closes a sheet.
- Nobody swipes with a mouse. In a `List` the right button offers what `on_swipe` and `on_move` do, and a row can be dragged. `context_menu` opens with the right button.
- `shortcut` and `on_key` hear a key while the window is in front. [Keys](keys.md) has more. `shortcut_label("Ctrl+S")` is `⌘S` on a Mac, for a hint in the app.
- The `label` of an `IconButton` appears when the pointer rests on it.
- Text without a `font_size` is as large as the system writes it: 13 on a Mac, where the controls are smaller than on a phone. Sizes that you name stay.
- `haptic` and `lock_orientation` do nothing.

## The window

`window_title` says what stands over the window, and `before_close` may keep it open. Both do nothing on phones and in browsers so far.

```rust
use uxide::prelude::*;

#[component]
fn Editor() -> impl IntoView {
    let (text, saved) = (signal(String::new()), signal(String::new()));
    let is_saved = move || text.get() == saved.get();
    window_title(move || if is_saved() { "Letter" } else { "Letter (not saved)" });
    before_close(move || is_saved());
    ux! { TextInput { value: text, multiline: true, grow: 1, label: "Letter" } }
}
```

The next click on the button that closes the window asks again. `close_window()` closes it without asking. The app ends with its window. At the next start the window is as large as it was.

How large it is at first, and how small people can make it, stands in `uxide.toml` under each target that has a window:

```toml
[mac]
width = 900         # 1000 without this
min_width = 480     # 360 without this

[gtk]
width = 900
min_width = 480

[windows]
width = 900
min_width = 480
```

## Files of the user

`Folders` works in a folder that the user has chosen, on computers and phones; a browser does not have it:

```rust
use uxide::prelude::*;

async fn first_note() -> Result<String, String> {
    let Some(folder) = Folders::pick().or(|| None).await else { return Ok(String::new()) };
    let files = Folders::files(folder.clone(), vec![".md".into()]).or(|| Ok(Vec::new())).await?;
    let Some(first) = files.first() else { return Ok(String::new()) };
    let contents = Folders::read(folder, &first.name).or(|| Err("not here".into())).await?;
    Ok(String::from_utf8_lossy(&contents.0).into_owned())
}
```

`Folders::changes` tells when another program has changed something. The example [`folio`](https://github.com/k18k/uxide/tree/main/examples/folio) is an app for notes that is built on it.

## macOS

<img src="../images/gallery-mac.jpg" alt="The gallery example in a window on a Mac">

An app for the Mac is built on a Mac, with Xcode, like one for the iPhone:

```bash
uxide run mac
uxide run mac --watch   # builds and starts again after every saved change
uxide run mac --hot     # loads the change into the running app, which keeps its state
```

It is made with Apple's Mac Catalyst: the views are those of iOS, drawn with the controls of the Mac. So your own Swift in `ios/` works there too, with `#[native_module(ios, mac)]`. `mac` is a [target](targets.md) of its own all the same, because a Mac has other hardware and other customs: `#[component(mac)]`, `#[component(not(mac))]` and `else` tell the two apart. A Swift file in `mac/` takes the place of the one with the same name in `ios/`.

To make `uxide check` compile for the Mac too, and to build an app to ship, add it to the platforms in `uxide.toml`:

```toml
[app]
platforms = ["ios", "android", "web", "mac"]
```

### What the Mac adds

- Shortcuts with `Ctrl` or `Alt` in their keys stand in the File menu with their names, and `Ctrl` is `⌘`. The other menus are those of the system.
- The title and the buttons of the first `Stack` are in the bar of the window.
- The app is in a sandbox, as the App Store wants it: it reaches the network and its own files. Modules that need more, such as the camera or `Folders`, add the right to do it. `[mac.entitlements]` adds others.
- `Secrets` are in the Keychain, which is only for apps with a `team` under `[ios]`. Without one a build of `uxide run` keeps them in a plain file and says so; a build to ship gives an error instead.

### Ship it for the Mac

```bash
uxide build mac              # an image (.dmg) that people download from you
uxide build mac --archive    # signed for the App Store
uxide submit mac             # uploads it
```

The app runs on Macs with processors from Apple and from Intel. macOS opens an app from the internet only if Apple knows who made it and has looked at it. For that set `team` under `[ios]` to the id of your team in the Apple Developer Program, and the [three variables of a key](ship.md#ios) for App Store Connect: then `uxide build mac` signs the app, asks Apple, waits for the answer and puts it into the image. Without a team the image works on your Mac only.

Under [`[mac]`](../reference/config.md#mac) stands what differs from the iPhone, such as the category in the store.

### What is missing on a Mac

- [Patches](patches.md) do not work there. They are made for the phones.
- `uxide build mac` was tried without a team. Signing, the question to Apple and the App Store were not, for want of an account: tell us [what you find](https://github.com/k18k/uxide/issues/156).
- An app that checks itself in a window tries the elements, navigation, dialogs, menus, keys, requests, sockets, files, folders, databases, dates, formats, files in `assets`, films and `WebView`, and fails when UIKit complains about something. The camera, the microphone, location, contacts, notifications and Touch ID compile and were not tried.

## Linux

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

To make `uxide check` compile for Linux too, and to build an app to ship, add it to the platforms in `uxide.toml`:

```toml
[app]
platforms = ["ios", "android", "web", "gtk"]
```

An app that has its [server](server.md#on-the-network) in the same crate keeps the feature `server` in a table of its own in `Cargo.toml`, as that page shows. A server and a desktop app are separate builds.

Only on Linux:

- In a narrow window `Tabs` are a row below.
- `share` offers to copy the text, and a file that is shared asks where to save it: a desktop has no sheet for sharing.
- The splash screen does nothing.
- A notification for later comes only if the app still runs then.

`storage` is a file in `~/.local/share/<id>`, the folder that `data_dir()` returns. `Secrets` are in the keyring of the desktop, such as GNOME Keyring or KWallet.

### Ship it for Linux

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

### Which systems it runs on

An app that is linked with the libraries of a new system does not start on an older one. So `uxide build gtk` links with those of Ubuntu 22.04, wherever you build. It downloads them once for each processor, about 50 MB, and keeps them in `~/.cache/uxide`. The app then runs on systems with glibc 2.35, GTK 4.6 and libsoup 3 or newer: Ubuntu 22.04, Debian 12, Fedora 36, and Arch and openSUSE Tumbleweed as they are today. Older ones, such as RHEL 9, need the Flatpak, and so do systems without glibc, such as Alpine.

Without Clang the app is built for this computer alone, with its own libraries, and the command says so.

Under [`[gtk]`](../reference/config.md#gtk) stands what shops show, and what a Flatpak may do. A `scheme` in `[app]` makes links like `myapp://order/7` open the installed app. The tests of Uxide install the packages in Ubuntu 22.04 and 24.04, Debian 12 and 13, Fedora, openSUSE Tumbleweed and Arch, and start an app there, on `x86_64` and, but for Arch, on `aarch64`. They build the Flatpak too. `armv7` is only built. Nobody has tried the program on a real desktop with a graphics card yet: tell us [what you find](https://github.com/k18k/uxide/issues/140).

### Widgets of your own

A component without a body, for `gtk` alone, is a widget of GTK:

```rust,ignore (its code is in another file)
#[component(gtk)]
fn Level(value: Signal<f64>) -> impl IntoView;
```

Its code is in `gtk/level.rs`, beside `src/`. Only a desktop app contains it. A function `widget` takes the properties and returns the widget, and an `effect` in it follows your signals:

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

### Camera, films and pages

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

### What is missing on Linux

- The compiler refuses `CallPicture`, `Lottie`, contacts, messages from a server, signing in with Apple and the question for a review, until you say [what takes their place](targets.md).
- Patches, encrypted databases and `uxide test` do not work for desktop apps yet, and `on_crash_report` hears only of panics.

## Windows

There is no app for Windows to ship yet, and no `uxide run windows`. [The plan](https://github.com/k18k/uxide/issues/139) says what comes in which order.

Since the next version the framework has the first part of it, for whoever works on Uxide itself: with the [switch for desktop apps](../contributing/architecture.md#a-server-and-a-desktop-app-are-separate-builds) an app opens a window of WinUI 3 with one `Text`, which follows its signals, the theme, and light and dark. `alert`, `confirm`, `window_title`, `before_close`, `window_size()`, timers and async code work too. Every other element shows a text that says it is not there yet, and a call of a module takes its fallback.

It needs Windows 11 and the [Windows App Runtime](https://aka.ms/windowsappsdk), which many computers have already because other apps bring it. Without it the app says so.
