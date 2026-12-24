# Hot reload

```bash
uxide run ios --hot
```

A saved change appears in the running app in well under a second, without a restart. Signals keep their values and you stay on the same tab.

The framework is loaded once and holds all state. Only your app's code is built and loaded again; its root component runs once more, and every signal created at the same place as before takes over the old value.

## Limits

- It works in the iOS simulator only. On Android and the web, `--watch` rebuilds and restarts the app or reloads the page.
- A signal keeps its value only if its type comes from the standard library or the framework. A signal holding a type of your own starts fresh, because that type may have changed shape.
- Signals are matched by source file and creation order. Adding a signal above others in the same file can hand those below the wrong value when the types are equal.
- Screens pushed on a `Stack` close, and a focused text field loses focus.
