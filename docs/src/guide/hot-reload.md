# Hot reload

This page explains hot reload: a saved change appears in the running app, and the app keeps its state.

```bash
uxide run android --hot
uxide run ios --hot
```

It takes less than a second, without a restart. You stay on the same tab, signals keep their values, and pushed screens [with an address](navigation.md) open again, with what was typed into them. Since 0.1.2: Android, and the screens that open again.

The framework is loaded once and holds all state. Only your app's code is built and loaded again; its root component runs once more, and every signal created at the same place as before takes over the old value.

It works on Android emulators and phones, and in the iOS simulator. iOS does not let an app on a phone load new code; a way around that is [planned](https://github.com/k18k/uxide/issues/117). In the browser `--watch` loads the page again; the address stays, and so does the screen.

If the code has a mistake, the app goes on with the last version until the next change. A change outside `src/`, such as in `uxide.toml`, `Cargo.toml` or a Kotlin file, restarts the app.

## Limits

- A signal keeps its value only if its type comes from the standard library or the framework. A signal holding a type of your own starts fresh, because that type may have changed shape.
- Signals are matched by source file and creation order. Adding a signal above others in the same file can hand those below the wrong value when the types are equal.
- Screens without an address, those opened with `push` instead of `go`, close, and so do sheets. A focused text field loses focus.
- The app contains all of Uxide's native modules, with their permissions, while you use it.
