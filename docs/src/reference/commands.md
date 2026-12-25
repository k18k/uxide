# The uxide command

Run it inside your app's folder. In a checkout of the Uxide repository, `cargo app` is the same command.

| Command | What it does |
|---|---|
| `uxide new <folder>` | Creates an app |
| `uxide run <platform>…` | Builds and runs on `ios`, `android`, `web`, several of them, or `all` |
| `uxide build <platform>` | Makes an optimized build to [ship](../guide/ship.md) |
| `uxide check` | Compiles for every platform in `app.platforms`, without building |
| `uxide open ios`, `uxide open android` | Opens the generated project in Xcode or Android Studio |
| `uxide --version` | Prints the version |
| `uxide --help` | Prints the full help |

## Options of `run`

| Option | Platform | |
|---|---|---|
| `--watch` | all | Builds again after every saved change, then restarts the app or reloads the page |
| `--hot` | iOS simulator | Loads changes into the running app and [keeps its state](../guide/hot-reload.md) |
| `--device <name>` | iOS | The simulator to use; a running one by default |
| `--device <serial>` | Android | The device to use, by its serial in `adb devices`. Needed when several are connected: one of them may be a phone with the released app. |
| `--port <number>` | web | The local port; 9000 by default |
| `--no-open` | web | Does not open the browser |

With several platforms, each line of output says which one it is about.

## Files it writes

| Folder | |
|---|---|
| `target/uxide/` | The generated Xcode, Gradle and web projects. Do not edit them. |
| `~/.uxide/tools/` | Tools it installs for itself, shared by all your apps |
