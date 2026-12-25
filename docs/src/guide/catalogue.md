# Crates with native code

These crates bring Swift, Kotlin and JavaScript along, with the permissions they need. An app only adds them with `cargo add`; there is no project file to change.

## From this project

| Crate | What it does | iOS | Android | Web |
|---|---|---|---|---|
| [`uxide-location`](https://github.com/k18k/uxide/tree/main/modules/uxide-location) | Where the user is, once or while they move | ✓ | ✓ | ✓ |
| [`uxide-contacts`](https://github.com/k18k/uxide/tree/main/modules/uxide-contacts) | Lets the user choose a phone number or an e-mail address, without a permission | ✓ | ✓ | – |
| [`uxide-calls`](https://github.com/k18k/uxide/tree/main/modules/uxide-calls) | Voice and video calls between two people (WebRTC) | ✓ | ✓ | ✓ |

They are not on crates.io yet. Until then take them from the repository, together with Uxide itself, since both must be the same:

```toml
[dependencies]
uxide = { git = "https://github.com/k18k/uxide" }
uxide-location = { git = "https://github.com/k18k/uxide" }
```

Where a crate does nothing, as in the last column, the compiler asks for a [fallback](modules.md#platforms-without-the-module) before the app runs.

Much of what needs a package elsewhere is in Uxide itself: [photos, files, secrets and notifications](files.md), [permissions and Face ID](permissions.md), [a database](database.md), [dates](dates.md), [web pages](web-view.md), [WebSockets and downloads](network.md), [drawings](canvas.md). It is built into an app only if the app uses it.

## Make one

```bash
uxide new --module uxide-pedometer
```

creates a crate with a working function on every platform, a test, and an app in `example` to try it. [Your own native code](modules.md) explains the parts.

- Call it `uxide-…`, so that people find it on [crates.io](https://crates.io/search?q=uxide).
- Say in its README on which platforms it works and what you tried it on.
- To have it listed here, open a pull request that adds a line to this page.
