# Roadmap

What Uxide has, what is partly there and what is missing. State of January 2027, version 0.11. On which platform each element, module and command works, and which gaps will stay, is in [What works where](https://docs.uxide.dev/reference/support.html).

## Principles

1. **No virtual DOM.** A component runs once. A signal is bound to one native view and updates only that view.
2. **Markup, not calls.** The `ux!` macro describes the UI.
3. **The platform's own views**, not a custom renderer. Children of a container go to the same places everywhere: by flexbox on the web, and by the same rules on iOS and Android.
4. **Batteries included, nothing in the way.** What most apps need works out of the box, the same on every platform. Every default can be replaced, and native elements and modules are for what is rare.
5. **An app ships what it uses.** Native code, permissions and frameworks for something the app never calls stay out of its build. So every module that Uxide offers can be in the one crate `uxide`, and none is a crate of its own.
6. **Developer comfort decides** every API question.
7. **A finished product.** A developer adds only Rust code. What Uxide offers is complete: nobody has to write the missing half in Swift or Kotlin, or on a server.
8. **Code and a guide, never a service.** Where a feature needs something outside of the app, such as Firebase, a domain or a key, Uxide has the code for it and a guide for setting it up. The account is the developer's own: Uxide runs no service and shares none.

## What it is for

Apps that people use after they sign in: at work, at home, on a phone and on a computer. For a marketing site or a blog, which has to be found by search engines and load at once, use a tool made for websites.

## The first version (MVP)

| | State |
|---|---|
| Addresses, links that open the app, the browser's back button | done |
| Native modules, with a fallback where a platform has none | done |
| Secrets, photos, files, notifications, the app in the background | done |
| Readable errors and an inspector for signals | done |
| Keys in `for`, layers, animations, failed images | done |
| One real app on physical phones and in both stores | it runs on phones, and waits for the review of the stores |

## Not planned

- **A renderer of our own.** Text input, accessibility, scrolling and the look of each platform come with its native views.
- **Replacing native code outside the stores.** iOS does not load machine code that was not signed with the app, and Google Play forbids it. Components that an interpreter runs are another matter: [patches](https://docs.uxide.dev/guide/patches.html) replace them. The [preview app](https://docs.uxide.dev/guide/preview.html) stands on the same ground.
- **Server-side rendering and tools for search engines.** See [what it is for](#what-it-is-for).
- **An element for maps.** Android has none of its own, so it would stand on a service of somebody else. A [`Native`](https://docs.uxide.dev/guide/native.html) element shows the map of your choice. (#243)
- **PDF in the framework.** It is a crate of its own, [uxpdf](https://docs.uxide.dev/uxpdf/), which works [in an app](https://docs.uxide.dev/guide/pdf.html) and without Uxide.

## Status

`[x]` done, `[~]` partly, `[ ]` missing. What is missing only on some platforms is not here but in [the table](https://docs.uxide.dev/reference/support.html).

### Core

- [x] Signals and effects that update single views
- [x] `ux!`, components with properties and children
- [x] Reactive properties (`disabled: move || ...`)
- [x] State is cleaned up together with its screen
- [x] Conditions: `if`, `if let`, `match`
- [x] `for`, which keeps the rows of unchanged items when they have a `key`. `List` is for long content.
- [x] Derived values (`memo`) and grouped changes (`batch`)
- [x] Queries: a cache by key, stale time, periodic refetching, retries, `invalidate` by key prefix, `set_query_data`, mutations
- [x] Async handlers, requests, dialogs and native calls to await, and computations on another thread, with progress and a way to stop them, in browsers in a worker. The app itself is on one thread everywhere, on purpose: see [Threads](docs/src/contributing/architecture.md#threads).
- [x] Context (`provide_context`, `use_context`)
- [x] `app_active()` tells when the app goes to the background, and `on_return` when a screen is on top again.

### Elements

- [x] `View`, `Row`, `ScrollView`, `Layers`, `Text`, `Button`, `Switch`, `Spinner`
- [x] `Icon`, drawn from SVG path data, with a starter set in `uxide::icons`
- [x] `Canvas` for charts and drawings, drawn by each platform itself: lines, areas, bars, dots, paths and texts, filled with colors or gradients. No pictures in it.
- [x] Forms from a struct: fields, structs inside, lists that grow, keyboards, rules, mistakes, steps, and a procedure of the server in `on_submit`
- [x] `TextInput` bound both ways to a signal: keyboards, autofill hints, secure entry, multiline, submit, focus from code, names for the return key
- [x] `Image` from the network, picked files and assets, with `alt`, `on_load` and `on_error`, kept on the device and decoded for their size. Those that move, move.
- [x] `List` with reused rows, also in columns. Tried with a million rows on iOS and 90,000 on the web; on Android only with short lists.
- [x] `alert`, `confirm`, dialogs with your own buttons and bottom sheets
- [x] `Slider`, `Select`, `Segments`, `RadioGroup`, `Checkbox`, `ProgressBar`, and menus of the system on a tap or a long press. No pictures in menus and no menus in menus.
- [x] The system's pickers for dates and times. No names of months and no calculations with dates.
- [x] `WebView` for a page from the network or from the app, with messages both ways
- [x] Files that ship with the app (`assets`)
- [x] Keys of a real keyboard (`on_key`) and shortcuts, listed by an iPad and by Android
- [x] Touch: taps, long presses, dragging and pinching on any container, swiping rows away, moving them to another place, pulling down to refresh.
- [x] `ScrollView` and `List` scroll from code and can stay at the end, also while the keyboard opens.
- [~] The keyboard does not cover content, and content avoids screen cutouts. No explicit control over safe areas.

### Layout and style

- [~] `padding` (also for single sides), `gap`, `align`, `justify`, `grow`, `width`, `height`, `min_width`, `max_width`, which can follow signals. `Layers` for things on top of each other. `wrap` for rows that break into lines. No absolute positions.
- [~] Background, corner radius (also for the top or the bottom alone), border (also on single sides), shadow, opacity, gradients.
- [x] Text size, weight, line height, alignment, line limit; custom fonts
- [x] Theme: role colors and custom colors, see-through ones too, light and dark, switched live
- [x] Different layouts for phones and computers: `wide()`, `window_size()`, `Tabs` as a sidebar, `if` at the root, a `Stack` beside a sidebar of your own.
- [~] Animations: opacity, offset, scale, rotation, flipping and background, turning and pulsing without an end, three ways to appear and to go away, and children that glide to a new place. `on_frame` for movements of your own, and `reduced_motion()` for people who want none. Sizes, the rows of a `List` and screens have no animation of your own.

### macOS, Linux and Windows

Apps in a window, with the views of each system: macOS and Linux since 0.5, Windows since 0.8.

- [x] `--cfg uxide_gtk` makes a build an app for Linux; a server is [another build](docs/src/contributing/architecture.md#a-server-and-an-app-are-separate-builds)
- [x] Linux: all elements, navigation, dialogs, network, storage, keys and menus, with [a guide](docs/src/guide/gtk.md). Tried only on virtual screens, with X11 and Wayland.
- [~] Linux: [most modules](https://docs.uxide.dev/reference/support.html#modules), tested with a made-up camera, microphone, browser and place
- [x] Components for some targets, checked by the compiler, with `else` for the others
- [x] macOS through Mac Catalyst: all elements, navigation, dialogs, the menu bar, keys, files, folders, databases, sockets and the rest that [an app in a window](tests/mac) tries by itself
- [~] macOS: modules that need a camera, a microphone, a finger or a permission [compile and are not tried](https://docs.uxide.dev/reference/support.html#modules)
- [~] `uxide run mac` with `--watch` and `--hot`, `uxide build mac`, `uxide submit mac`. Signing with a team, notarization and the App Store have not been tried.
- [x] `uxide run gtk`, and `uxide build gtk` with `.deb`, `.rpm` and a package for pacman, for `x86_64`, `aarch64` and `armv7`
- [x] A manifest for Flatpak
- [ ] Linux: AppImage, Snap, signed packages
- [~] Windows with WinUI 3: all elements, navigation, dialogs, network, storage, keys and menus, `uxide run windows` and `uxide build windows`, with [a guide](docs/src/guide/windows.md). What a camera, a microphone or a finger is needed for [is not tried](https://docs.uxide.dev/reference/support.html#modules).
- [x] Windows: an installer, with `uxide build windows --msi`
- [ ] Windows: a package for the Microsoft Store, `uxide test windows`, patches

### Navigation

- [x] `Stack` with a title bar whose title follows signals and that has buttons, `push`, `pop`, `pop_to_root`, `replace`; the Android back button
- [x] `Tabs` with icons and badges
- [x] Sheets (`sheet`, `dismiss`)
- [x] Addresses (`#[derive(Route)]`, `routes`, `go`), the browser's address bar, back and forward
- [~] Links that open the app: a scheme of its own, and domains. Domains have not been tried with a real site.

### Platform APIs

- [~] Network: one `Request` everywhere, a shared base URL and headers, forms with files, WebSockets that connect again by themselves, streams that miss nothing, downloads and uploads of large files with progress. No transfers in the background.
- [x] Local storage (`storage`), `Secrets` in the Keychain, the Keystore or encrypted in the browser, and folders for crates that keep files
- [x] Clipboard, haptics, opening URLs, sharing text, device language, timers
- [~] Keeping the screen on, locking the orientation of a screen, asking for a review.
- [~] Films and sounds, also with the screen off, and recording from the microphone. Picture in picture, and buttons for the next title on the lock screen. No picture on the lock screen.
- [x] Lottie animations, in JSON and as `.lottie`, with the libraries of Airbnb. Not tried on a phone yet.
- [~] Scanning QR codes and barcodes. Not tried with the camera of a phone yet.
- [x] Photos, the camera and files; sharing and saving a file
- [x] A database: SQLite with transactions, bytes and migrations, also encrypted with SQLCipher
- [~] Notifications the app plans itself, with a link, and [messages from a server](docs/src/guide/push.md) through Apple, Firebase and Web Push. The app can look at them before the user does, also while it is closed, and let the phone ring for a call. The app sets the number on its icon. They can have buttons and a field for an answer on iOS and Android. Tried with real keys in the simulator, an emulator and on an iPhone, where calls ring while it is locked. Not on a phone with Android yet. No pictures in them.
- [~] Signing in: OAuth 2 with PKCE in the system's browser, and Sign in with Apple on iOS. Not tried with the real Apple and Google yet; no sheet of Google on Android, which needs its library.
- [x] Asking for permissions, Face ID and fingerprints, also with the code of the phone, secrets that need them
- [x] The location, choosing a contact, and calls between two people
- [x] Your own native elements (`Native`), with any data in and out; Swift packages and frameworks from `uxide.toml`
- [x] Your own native code without a view (`#[native_module]`) in Swift, Kotlin and JavaScript; the compiler asks for a fallback where a platform has none; crates can bring native code, and `uxide new --module` creates one

### Developer experience

- [x] Tests without a screen (`headless`), and the same tests on real views (`uxide test`)
- [ ] Comparing screenshots with stored ones; pictures of a browser
- [x] `uxide new`, `run`, `build`, `open`; several platforms at once
- [x] Starts with several screens (`uxide new --template`), and `uxide upgrade` for the next version
- [x] A [playground in the browser](https://playground.uxide.dev/), and [the server for it](https://github.com/k18k/uxide/tree/main/playground) to host your own
- [x] Projects generated from `uxide.toml`; every icon size made from one image
- [x] `--watch` on every platform
- [x] [Documentation](https://docs.uxide.dev/) with tested examples
- [x] A skill for coding agents, with tested examples, and an `AGENTS.md` in new apps
- [x] Hot reload that keeps state and the open screens, on every platform; on iOS in the simulator only. The [documentation](https://docs.uxide.dev/guide/hot-reload.html) lists its limits.
- [~] A panic in a handler shows an alert instead of closing the app (iOS and Android). On the web it stops the app after showing the message.
- [~] Readable errors for the usual mistakes in `ux!`. Some type errors are still hard to read.
- [x] Inspector, in the app and on your computer: the elements with their place in the code, the signals, and what has changed why
- [x] Completion and documentation inside `ux!` in the editor, also in half-written code, and `uxide fmt`
- [x] A tutorial from an empty folder to a phone, a guide for people who know React, and one for moving an Expo app

### Production

- [x] An app contains only the native modules it calls, with their permissions, and only the elements it uses. CI checks the second with the smallest app.
- [~] Signed releases (`uxide build ios --archive`, `uxide build android --bundle`) and `uxide submit`. One app has gone to both stores and waits for its review.
- [x] Which screens are used, for any analytics service (`on_screen`), and the question of App Tracking Transparency
- [x] Switches and a minimum version from a file on any server (`flag`, `update_required`)
- [~] [Patches](https://docs.uxide.dev/guide/patches.html) for marked components, without a new version in the stores. Not tried on a phone or in a store's review yet
- [x] A splash screen of your own, which can wait for the first data
- [x] Web builds with fingerprints in the file names, for hosts that let browsers keep them
- [x] Several builds of one app side by side, such as staging and production (`--variant`)
- [x] What the stores ask for: a privacy manifest on iOS, memory pages of 16 KB on Android
- [~] Tried in simulators, emulators and browsers, and with apps on a real iPhone and a real Android phone. Not every feature has been tried on a phone.
- [~] Accessibility: tappable containers are buttons with a name, `label` and `selected` say the rest, the compiler finds buttons without a name, and texts follow the size set in the system. No audit.
- [x] Translations checked by the compiler, plural forms, amounts and dates of the region, layout from right to left
- [x] Crash reports that name the functions and lines (`on_crash_report`, `uxide symbolicate`). Not for traps in Swift and unsafe code.
- [x] A workflow that tests and ships an app without a Mac (`uxide ci github`), not run against the stores yet

### Later

- [x] A server in Rust in the same project, sharing types with the app, called like functions: `rpc::query`, `rpc::mutation` and `rpc::subscription` with a router, middlewares, typed errors and limits
- [~] A preview app for running a project on a phone from a QR code (`uxide run --preview`). Not in the stores yet, and not tried on a phone

## Measurements

The app in `examples/tour`, December 2026:

| | Result |
|---|---|
| iOS release build for a device | 1.1 MB for the whole app (before the theme and queries were added) |
| Android release APK for three architectures, unsigned | 4.8 MB |
| Web, WebAssembly module | 575 kB, 144 kB gzipped |
| First run on Android, with compilation and Gradle | 20 s; later runs about 5 s |
| Rebuild and restart after a change (iOS, `--watch`) | about 2 s |
| Loading changed code without a restart (`--hot`) | 0.2–0.5 s |
| A list with a million rows (iOS) | responds at once, 0% CPU when idle, 390 MB of memory |
| A list with 90,000 rows (web) | 2 ms to change the row count, 15 rows in the DOM |

Start time, memory, sizes and scrolling next to the same app made with Expo are in [Measurements](https://docs.uxide.dev/contributing/measurements.html), from an emulator and a simulator. They have not been measured on phones.
