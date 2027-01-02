# Windows

This page shows how an app becomes a program for Windows, with the controls of WinUI 3. Since 0.8. What every app in a window has stands in [Apps in a window](window.md).

<img src="../images/gallery-windows.jpg" alt="The gallery example in a window on Windows">

An app for Windows is built on Windows 11. It needs nothing but Rust:

```bash
cargo install uxide-cli
uxide new my-app
cd my-app
uxide run windows
uxide run windows --hot     # shows every saved change, and the app keeps its state
```

There is no C#, no .NET, no Visual Studio and no project file. `uxide doctor` says if something is missing after all:

- The installer of Rust offers the Build Tools of Visual Studio, because the usual kind of Rust for Windows, `msvc`, links with them. The other kind comes with its own linker: `rustup default stable-gnu`. Uxide works with both.
- The Windows App Runtime has the libraries of WinUI. Many computers have it already, because other apps bring it. If it is missing, the app asks whether it may install it.

The app has to say that it is for Windows too, in [the list of its platforms](targets.md#the-platforms-of-an-app):

```rust
# use uxide::prelude::*;
# #[component]
# fn App() -> impl IntoView {
#     ux! { Text { "Hello" } }
# }
#[uxide::main(ios, android, web, windows)]
fn main() {
    uxide::launch(App);
}
```

On a Mac or on Linux `uxide check` says that Windows was not checked and goes on with the others. The part for Windows is not compiled there.

An app that has its [server](server.md#on-the-network) in the same crate keeps the feature `server` in a table of its own in `Cargo.toml`, as that page shows. A server and an app are separate builds.

Only on Windows:

- `share` and `share_file` open the share sheet of Windows.
- `pick_photo` opens the dialog for files, with pictures only.
- Windows allows a program the camera, the microphone and the place in its settings, for all programs together. So `Permission` asks nobody, and says what the settings say.
- A notification for later comes only if the app still runs then.
- `Biometrics` asks Windows Hello, which may take the PIN in place of a face or a finger.
- The splash screen does nothing.

`storage` is a file in `%LOCALAPPDATA%\<id>\Data`, the folder that `data_dir()` returns. Windows encrypts `Secrets` for the user who is signed in.

## Ship it for Windows

```bash
uxide build windows
```

makes an optimized program in `target/uxide/<app>/windows-release`:

| | |
|---|---|
| `<name>\` | A folder with `<name>.exe`, and your `assets` and fonts beside it. It starts from wherever it is |
| `<name>-<version>-x86_64.zip` | The folder as one file |
| `<name>-<version>-x86_64.msi` | [The installer](#the-installer), only with `--msi` |

The tour of Uxide is 2 MB that way. The program has your icon, and the name and version from `uxide.toml`. [`developer`](../reference/config.md#windows) says who made it. It is for the processor of the computer that builds it.

Neither the program nor the installer has a signature, so Windows warns people who have downloaded it. [`signtool`](https://learn.microsoft.com/windows/win32/seccrypto/signtool) adds one, with a certificate that you buy.

If the Windows App Runtime is missing on a computer, the app asks at its first start whether to install it, with `winget`, which is a part of Windows 11.

A `scheme` in `[app]` makes links like `myapp://order/7` open the app, once it has been started for the first time. It opens in the window that is there already: an app runs only once.

### The installer

```bash
uxide build windows --msi
```

makes an installer too. In 0.8.1 every build made one; the option is there since 0.9.

Whoever opens the `.msi` file gets the app into the Start menu and the list of installed apps in the settings of Windows, and it starts at once.

- It installs for one user, in `%LOCALAPPDATA%\Programs\<name>`, and asks for no administrator.
- A newer version takes the place of the older one. Windows knows both by the `id` in `uxide.toml`: with another `id` it is another app.
- An older version refuses to replace a newer one, so raise `version` for every release. Windows compares three numbers, up to `255.255.65535`; with a larger one, such as `2026.1.0`, the command fails and makes only the folder and the `.zip`.
- What the app has saved is in another folder and stays, also when the app is removed.
- `msiexec /i <file> /qn` installs it without a window, and does not start it.

There is nothing to set up: the name, the icon, the version and `developer` come from `uxide.toml`, and the tools are a part of Windows.

## Controls of your own

A component without a body, for `windows`, is a control of WinUI:

```rust,ignore (its code is in another file)
#[component(windows)]
fn Level(value: Signal<f64>) -> impl IntoView;
```

Its code is in `windows/level.rs`, beside `src/`. Only an app for Windows contains it. A function `widget` takes the properties and returns the control:

```rust,ignore (its code is in another file)
use uxide::prelude::*;
use uxide::windows::winui::{RangeBase, Slider};
use uxide::windows::{base, did, handler, keep};

pub fn widget(value: Signal<f64>) -> Slider {
    let slider = did(Slider::new());
    // The value belongs to the class that a slider is made of.
    let range: RangeBase = base(&slider);
    let source = range.clone();
    let changed = handler(move || value.set(did(source.Value())));
    keep(did(range.ValueChanged(move |_, _| changed())));
    effect(move || did(range.SetValue(value.get())));
    slider
}
```

`uxide::windows` has what this needs:

| | |
|---|---|
| `winui` | The classes that Uxide itself uses. For others make bindings of your own with [`windows-bindgen`](https://crates.io/crates/windows-bindgen) |
| `did(result)` | The value of a call. It panics if Windows refuses it, and the app shows the message |
| `base(&control)` | The control as one of the classes that it is made of, whose functions it has too |
| `handler(run)` | A handler as WinUI wants it. It may use signals and controls |
| `keep(listening)` | Listens for as long as the component is there |

With `#[component(gtk, windows)]` one component has a file in `gtk/` and one in `windows/`. On the other targets [`else`](targets.md) takes its place. The example `gallery` has stars that are made this way.

A [module](modules.md) with `windows` in its list has its functions in such a file too, `windows/printer.rs` for `Printer`, as [for Linux](gtk.md#widgets-of-your-own).

## Camera, films and pages

These use what is a part of Windows, so there is nothing to install:

| | |
|---|---|
| `take_photo` | A dialog with the picture of the camera |
| `Scanner` | The reader for codes in Windows |
| `record_audio` | An MP4 file with AAC |
| `player`, `Video`, `play_sound` | The player of Windows, with the formats that it knows |
| `keep_playing` | Windows shows the title, and media keys work |
| `sign_in` | The browser of the user. `redirect` is a link of the app, such as `notes://signed-in`, or `http://127.0.0.1/signed-in`: then the app listens there itself |
| `WebView` | WebView2, the engine of Edge. The page lies above everything else in its place, so it hides while a menu or a dialog of the app is over it |

## What is missing on Windows

- The compiler refuses `CallPicture`, `Lottie`, `GuardedSecrets`, contacts, messages from a server, signing in with Apple and the question for a review, until you say [what takes their place](targets.md).
- Patches, encrypted databases and `uxide test` do not work on Windows yet, and `on_crash_report` hears only of panics.
- There is no package for the Microsoft Store yet.
- The camera and the scanner were not tried with a real camera, and nobody has built an app for a processor with ARM.
