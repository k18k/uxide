# The uxide command

This page lists every command of `uxide` and its options. Run it inside your app's folder. In a checkout of the Uxide repository, `cargo app` is the same command.

| Command | What it does |
|---|---|
| `uxide new --module <folder>` | Creates a crate with native code of its own, and an app to try it |
| `uxide new <folder>` | Creates an app. `uxide new .` does it in the current folder, such as a fresh clone; your README, license and `.gitignore` stay. `--template` starts with [more than one screen](../start.md#a-start-with-more-screens), `--ci github` adds the [workflow](../guide/ci.md) |
| `uxide doctor` | Checks that everything the platforms of the app need is installed, and says how to get the rest. Fails if something is missing |
| `uxide test <platform>…` | Runs the tests in `#[uxide::tests]` on [real views](../guide/testing.md#the-same-test-on-real-views); `--only <text>` picks some |
| `uxide run <platform>…` | Builds and runs on `ios`, `android`, `web`, several of them, or `all`; `mac`, `gtk` and `windows` open the app in [a window](../guide/window.md) of this computer |
| `uxide build <platform>` | Makes an optimized build to [ship](../guide/ship.md); for the stores `ios --archive`, `android --bundle` and `mac --archive`. `gtk` makes packages for Linux, `windows` a folder and a `.zip`, and with `--msi` [an installer](../guide/windows.md#the-installer) too (since 0.9). `android --test-key` is for [trying it on a phone](../guide/ship.md#try-a-release-build-on-a-phone) |
| `uxide submit ios`, `uxide submit mac`, `uxide submit android` | Uploads the build made with `--archive` or `--bundle` to TestFlight, or to a track of Google Play: `--track internal`, which is the default, `alpha`, `beta` or `production` |
| `uxide patch ios android` | Makes a signed [patch](../guide/patches.md) for the apps in the stores, or for one platform. `--back` takes all patches back |
| `uxide patch keys` | Makes the two keys that sign patches, and prints what belongs into `uxide.toml` |
| `uxide ci github` | Writes a [workflow](../guide/ci.md) that tests every push and ships every tag |
| `uxide symbolicate <file>` | Names the functions and lines of a [crash report](../guide/after-release.md#crash-reports) |
| `uxide clean` | Deletes old builds to make [space on the disk](#space-on-the-disk). `--all` deletes everything that can be built again |
| `uxide upgrade`, `uxide upgrade <version>` | Takes the [newest version](#a-newer-version) of Uxide, or this one |
| `uxide check` | Compiles for every platform in `#[uxide::main(…)]`, without building |
| `uxide fmt` | Formats Rust like `cargo fmt`, and the inside of `ux!` too. `--check` only says what is not formatted; `--stdin` is for [editors](../guide/editor.md#formatting) |
| `uxide open ios`, `uxide open mac`, `uxide open android` | Opens the generated project in Xcode or Android Studio |
| `uxide --version` | Prints the version |
| `uxide --help` | Prints the full help |

- Since 0.1.2: `new --module`, `new .`, `new --ci`, `doctor`, `test`, `submit`, `ci`, `symbolicate`, `fmt`, `build ios --archive`, `build android --bundle`.
- Since 0.2: `new --template`, `upgrade`.
- Since 0.4.1: `patch`.
- Since 0.5: `mac` and `gtk`.
- Since 0.6: `run --preview` and `preview install`.
- Since 0.8: `windows`.
- Since 0.10: `clean`, and `build android --arch`.

## Options of `run`

| Option | Platform | |
|---|---|---|
| `--watch` | all | Builds again after every saved change, then restarts the app or reloads the page |
| `--hot` | all, on iOS the simulator | Loads changes into the running app and [keeps its state](../guide/hot-reload.md) |
| `--device <name>` | iOS | The simulator to use; a running one by default |
| `--device <serial>` | Android | The device to use, by its serial in `adb devices`. Needed when several are connected: one of them may be a phone with the released app. |
| `--inspect` | all | Shows the elements and signals of the running app, and what has changed why, [in your browser](../guide/inspector.md) |
| `--env NAME=value` | all | What `uxide::env("NAME")` returns in the app. May be repeated |
| `--phone` | web | Also serves the app to other devices in your network, and shows a QR code that opens it on a phone |
| `--preview` | in place of a platform | Shows a QR code that opens the app in [Uxide Preview](../guide/preview.md) on a phone. Since 0.6 |
| `--port <number>` | web, `--preview` | The local port; 9000 by default, 4747 for a preview |
| `--no-server` | all | Leaves out the [server](../guide/server.md#run-both) of the app. Since 0.6 |
| `--no-open` | web | Does not open the browser |

Since 0.1.1: `--device` for Android. Since 0.1.2: `--hot` for Android, `--inspect`, `--env`, `--phone`. Since 0.6: `--hot` for the web and Linux. Since 0.8: `--hot` for Windows.

`--variant <name>` works with every command that builds or uploads: [another build of the app](../guide/variants.md), as `uxide.toml` describes it. Since 0.2.

With several platforms, each line of output says which one it is about. `--verbose` works with every command and shows all that Xcode and Gradle print.

## Values for development

A test server or an account to sign in with does not belong into the code. Give it to the running app. Since 0.1.2.

```bash
uxide run ios --watch --env API_URL=http://localhost:8008
```

```rust
use uxide::prelude::*;

# let app = uxide::headless::Headless::mount(|| "");
let server = env("API_URL").unwrap_or("https://api.example.com".into());
# assert_eq!(server, "https://api.example.com");
```

Values that everybody on the project uses go into [`uxide.toml`](config.md). `--env` wins over them. Only `uxide run` hands them over: in the app you ship `env` returns `None`. A test sets one with `app.set_env("API_URL", "…")`.

## On a phone without a cable

`uxide run --preview` shows the app itself on a phone, with native views: see [Your app on a phone in a minute](../guide/preview.md). `--phone` lets a phone in the same network open the web version of your app. Since 0.1.2.

```bash
uxide run web --watch --phone
```

Point the camera of a phone in the same network at the QR code. The app opens in its browser, and loads again after every saved change. Everyone in that network can open it while the command runs, so the option is off by default. The address has no HTTPS, so what browsers allow only there does not work, such as [`Secrets`](../guide/files.md#secrets).

## A newer version

```bash
uxide upgrade
```

Since 0.2. The command and the framework belong together, so this changes both: it installs the newest `uxide-cli`, raises `uxide` in every `Cargo.toml` of the workspace and in the workflow of `uxide ci github`, and updates `Cargo.lock` for it. Names that a version has changed are written anew in your code. A `uxide` from a path or a repository stays as it is.

Commit before, so that `git diff` shows what it did. Run `cargo test` and `uxide check` after it: what needs a decision is left to you and the compiler, and the [changelog](https://github.com/k18k/uxide/blob/main/CHANGELOG.md) says why. Before 1.0 a new minor version (0.x) may change the API.

## Space on the disk

Rust keeps what it has compiled, for every platform, processor and variant, and deletes nothing by itself. With large libraries that is many gigabytes after some days. `uxide doctor` says how much it is, and `run`, `test` and `build` warn when less than 10 GB are free.

```bash
uxide clean
```

deletes release builds, the generated projects and what `--hot` has compiled. The next `uxide run` is still quick. `uxide clean --all` deletes the rest too, and the next build starts from nothing. Neither deletes the names and lines of your releases in `target/uxide/…/symbols`, without which a [crash report](../guide/after-release.md#crash-reports) cannot be read. `cargo clean` does. Since 0.10.

## Size and speed of a build

Uxide has its own defaults for apps on phones, because those of Cargo are for programs on a computer. Since 0.10.

| | In `run` and `test` | In `build` |
|---|---|---|
| Your code | not optimized, so that a change is there quickly | `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1` |
| Dependencies | `opt-level = "s"`, `codegen-units = 1`, no debug information | the same |
| Names of functions | left out of the app; it stays in `target` | left out of the app, and kept for crash reports |

Whatever your `Cargo.toml` says under `[profile.dev]`, `[profile.dev.package."*"]` or `[profile.release]` wins. For the fastest code instead of the smallest, for example:

```toml
[profile.release]
opt-level = 3
```

A panic still names its file and line. To step through your code in Xcode, set `debug = "full"` under `[profile.dev]` and `UXIDE_NAMES = ""` under `[ios.build_settings]`: the debugger needs the names in the app. Then start it from `uxide open ios`.

## Files it writes

| Folder | |
|---|---|
| `target/uxide/` | The generated Xcode, Gradle and web projects. Do not edit them. |
| `~/.uxide/tools/` | Tools it installs for itself, shared by all your apps |
