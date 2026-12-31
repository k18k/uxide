# Hot reload

This page explains hot reload: a saved change appears in the running app, and the app keeps its state.

```bash
uxide run ios --hot
uxide run android --hot
uxide run web --hot
uxide run gtk --hot
uxide run windows --hot
uxide run mac --hot
uxide run all --hot       # every platform of the app at once
```

On phones it takes less than a second, without a restart. You stay on the same tab, signals keep their values, and pushed screens [with an address](navigation.md) open again, with what was typed into them. Since 0.1.2: Android, and the screens that open again. Since 0.5: `mac`. Since 0.6: `web` and `gtk`. Since 0.8: `windows`.

The framework is loaded once and holds all state. Only your app's code is built and loaded again; its root component runs once more, and every signal created at the same place as before takes over the old value.

It works on Android emulators and phones, and in the iOS simulator. iOS does not let an app on a phone load new code. There [`uxide run --preview`](preview.md) does nearly the same, since 0.6.

In a browser and on Windows it is different: the framework starts again too.

In a browser the page loads again, which takes the time of a build, two or three seconds for a small app. The app leaves its signals and its open screens for the new page, which goes on from there. `--watch` loads the page again without that: the address stays, and everything else starts fresh.

If the code has a mistake, the app goes on with the last version until the next change. A change outside `src/`, such as in `uxide.toml`, `Cargo.toml` or a Kotlin file, restarts the app.

Windows lets nobody change a program while it runs. So the new version starts in the place of the old one, with its signals and its open screens, and the window stays where it was. That takes the time of a build, about four seconds for a small app.

## Limits

- A signal keeps its value if its type comes from the standard library or the framework. One with a type of your own starts fresh, because that type may have changed shape, unless the type has `Serialize` and `Deserialize` and the signal is a `let` in a component: then the value is written down and read again. Since 0.6.
- In a browser and on Windows every value has to be written down. So a signal outside a component, or in a struct, keeps only texts, numbers, `bool`, and an `Option` or a `Vec` of them.
- Signals are matched by source file and creation order. Adding a signal above others in the same file can hand those below the wrong value when the types are equal.
- Screens without an address, those opened with `push` instead of `go`, close, and so do sheets. A focused text field loses focus.
- The app contains all of Uxide's native modules, with their permissions, while you use it.

## In a large app

A change is there in 0.2 seconds in a small app. In one with a large library, such as the SDK of a messenger, it is about one second, on an iOS simulator and an Android emulator. Until 0.10.0 it was 1.5 and 2 seconds.

For that Uxide compiles your app twice when you start it. The first library stays loaded, and later versions take from it what has not changed: above all the inside of the libraries that you use. So a start takes a few seconds longer, and the first change after it can too.

- Leave your own code unoptimized while you develop. With `opt-level = 1` under `[profile.dev]` the same change took ten seconds. The libraries [are optimized](../reference/commands.md#size-and-speed-of-a-build) all the same.
- A build script (`build.rs`) in the app's own crate costs a little: then Cargo looks at everything after each change, because the script may read your code.
