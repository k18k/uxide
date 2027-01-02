# Changelog

The three crates `uxide`, `uxide-macros` and `uxide-cli` share one version. Before 1.0, a new minor version (0.x) may change the API.

## Unreleased

- **The platforms of an app stand in its code, and the compiler compares everything with them**: `#[uxide::main(ios, android, web)]`. Where a module or a component does not work on one of them, it asks for `.or(…)` or `else { … }`, whichever platform you compile for. Until now whoever worked on the Android app heard of a gap on the web only when somebody compiled for the web. It is a part of the usual compilation, so editors show it too. See [the guide](https://docs.uxide.dev/guide/targets.html#the-platforms-of-an-app). **Change**: take `platforms` out of `uxide.toml` and write the list there; `uxide upgrade` does both. Without the key it was `ios, android, web`. A variant can no longer have platforms of its own. In a library a module that does not work everywhere always needs a fallback, or the function returns `Call<Module, T, List>`.
- **`open_app_settings()` says where it does not work**, like the other calls of a module. In a browser, on Linux and on Windows it did nothing, and nobody heard of it. **Change** `on_click: open_app_settings` to `on_click: || open_app_settings().run()`. In an app for the web, Linux or Windows the compiler asks for a fallback too: `open_app_settings().or(|| alert("No camera", "Allow it in the browser.")).run()`. In tests it is in `app.native_calls()` and no longer in `app.opened_urls()`. On a Mac it opens the page of the system that lists what each app may use.
- **Links and mentions in a text**: `Span::new("@ada").on_click(|| …)` and `Span::link("the guide", "https://…")`. A tap beside them still belongs to the row around the text, and screen readers and tests find them. Not on Windows yet. See [the guide](https://docs.uxide.dev/guide/elements.html#links-and-mentions). (#241)
- `uxide test`: a text with `spans` is one text in a browser too, and one that is `selectable` is no longer taken for a field on iOS.
- `cargo test` with `#[uxide::tests]` failed for an app whose `main` asks for something before `launch`, such as `env("API_URL")`: "no platform on this thread".
- A new example, [Kitchen sink](https://github.com/k18k/uxide/tree/main/examples/kitchen-sink): everything that Uxide can do in one app, to try on a device, with a report at the end. Also [in a browser](https://kitchen-sink.uxide.dev/).
- Web: in an app with a menu, `open_url` and `sign_in` did nothing: a function of the menus had taken the place of `window.open`. The same could happen with a function in a file of your own in `modules/`.
- **A picture that is the icon too** can be shown with `asset("icon.png")`. Uxide left the icon out of the assets, so there was nothing to show, and no error. An app whose icon is in its folder of assets gets larger by that file: put it beside the folder if you do not show it.
- `Split` has a wider handle with a grip on phones and tablets, and the pointer in a browser says that the line moves.
- Web: `haptic()` is long enough to be felt on phones whose motor starts slowly.
- iOS and macOS: `player("")`, for a recording that is still to be made, no longer shows an error at the start.
- macOS: an app that calls `Notifications::register` can be built without a `team`. It runs without that right, and the command says so.
- `uxide test mac` waits for the end of a transition and of the splash screen before it clicks, and `uxide test android` finds a field by its `label`.
- iOS: in an app with `on_key` or `shortcut` a menu no longer opens the keyboard, which could cover the `Select` that was tapped.
- The scanner opens in the iOS simulator too, without a picture, as the camera of the system does there. It was an error before, so nobody could see the screen.
- Android: an element with a `border_color` that one can see through keeps its `shadow`, and the shadow is not cut off at the edge of the element around it.

## 0.11.0 (2027-01-02)

New, on iOS and Android:

- **The app can look at a message of a server before the user sees it**, also while it is closed: `Notifications::on_wake` in a function with `#[uxide::wake]`. For messages that are encrypted, or that only say where to look. See [the guide](https://docs.uxide.dev/guide/push.html#while-the-app-is-closed).
- **Buttons in a notification, and an answer typed into it**: `Notification::new(…).reply("answer", "Answer").button("read", "Mark as read").show()`. `Notifications::on_button` hears of them, also while the app is closed. See [the guide](https://docs.uxide.dev/guide/files.html#buttons). (#231)
- **The number on the icon of the app**: `Notifications::badge(count)`, also in `#[uxide::wake]`, so that it is right while the app is closed. On the Mac and in browsers too. See [the guide](https://docs.uxide.dev/guide/files.html#notifications). (#230)
- **Calls that ring**, with CallKit on iOS and over the lock screen on Android: `Wake::Ring` and `Ringing`. With `own_sound` an answered call stays one of the system on iOS and works on a locked phone. `Ring::new("7", "Ada").video().call()` is for a call that the user starts: on iOS it is on the lock screen with its buttons. See [the guide](https://docs.uxide.dev/guide/push.html#calls-that-the-user-starts). (#216)
- **Frames of your own**: `CameraVideo` gives the frames of a camera to Rust, and the element `VideoFrames` shows those that Rust brings, for video calls. See [the guide](https://docs.uxide.dev/guide/media.html#frames-of-your-own). The iOS simulator, which has no camera, gives a made-up picture (#218).
- **The screen in a call**: `ScreenVideo::start(|frame| …)` gives the frames of the screen, of everything on Android and of the app itself on iOS. See [the guide](https://docs.uxide.dev/guide/media.html#show-the-screen-to-others). (#232)
- **The sound of a call that the app makes itself**: `CallSound` prepares the phone for WebRTC and keeps the call alive behind other apps. It knows where the sound can go and where it goes now, and sends it to Bluetooth, a cable, the ear or the loudspeaker (#224). `uxide::android::java()` gives such a library what it needs of Java, and `dependencies` takes `.jar` files.

New, on every platform:

- **Forms that come from a struct**: `form::<SignUp>()` and `Form { form: form, on_submit: join, "Join" }` make the fields, their keyboards, their rules and what is said about mistakes out of a struct with `#[derive(Uxv)]`. `Field { of: SignUp::EMAIL }` is for a layout of your own. See [the guide](https://docs.uxide.dev/guide/forms.html). (#240) Structs inside and lists that grow are a part of it, and `on_submit: api::orders::place, on_done: |order| …` sends the data to a procedure: the button waits, and what the server refuses stands at its field, also deep in a list.
- **A server checks what apps send, by itself.** The types of a procedure take `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv), and their rules run before the procedure does. The app gets all mistakes at once as `Failed::Invalid(errors)`, each with the way to it, such as `order.lines[0].count`. See [the guide](https://docs.uxide.dev/guide/server.html#the-input-is-checked). (#263)
- **Rules that ask the server**, such as whether something is in stock: `#[uxv(server = is_in_stock)]` at a field, and a function with `#[rpc::server]`. They run before the procedure, nothing of them is in the app, and a procedure without the context that they need does not compile. See [the guide](https://docs.uxide.dev/guide/server.html#rules-that-ask-the-server). (#263)
- **`WebView` with `before`**: JavaScript that runs in each page before its own scripts, for settings that a page asks for at its start. In a browser only in your own pages. See [the guide](https://docs.uxide.dev/guide/web-view.html#something-for-the-start-of-a-page). (#233)

New, for developers:

- **Tests answer a call**: `app.answer_call()`, `app.end_call()` and `app.mute_call(true)`, with `cargo test`, in the iOS simulator and, for a call that rings, on Android. See [the guide](https://docs.uxide.dev/guide/testing.html). (#219)
- The command says so when another version of `uxide` wrote the project for Xcode, Gradle, Linux or Windows last, and one built from a branch says its commit: `uxide 0.11.0+20a09b0`. Two versions on one computer led to errors of Xcode that had nothing to do with the app. (#220)

An iOS app with a function for messages (`#[uxide::wake]`) has the Rust code once, in a framework that the app and its program for messages share, in a release and while you try it on an iPhone. Otherwise both would have all of it: a release of 47 MB instead of 80 in an app with large libraries. It does not work with `xcframeworks`, and there both keep their own.

Fixed:

- Android: an app that rings but shows no notifications of its own got an error instead of a call, since the icon was missing. (#216)
- iOS: `push`, `pop` and sheets while nobody sees the app, as after a call that was answered behind the lock. They waited in the middle of their animation, and what came after them was lost.
- `data_dir()` and `cache_dir()` work on every thread. They panicked outside of the main one, where a library that opens its database in the background calls them. (#214)
- `go` shows an error in a debug build when the app has no `routes`, or none for this address, and a link that nothing opens is a line in the log. Until now both did nothing, without a word. (#229)
- iOS: `CameraVideo` gives upright pictures in landscape too. Not tried on a phone yet. (#217)
- Fewer messages in every build that nobody can do anything about. (#227)
- Android: `Notifications::register` failed at every start after the first one with "Must not be called on the main application thread". The token from before stayed right, but nobody heard of it.
- `uxide run ios android` and `run all` stopped the server of the app as soon as the apps were open.
- iOS: a `TextInput` with more than one line in a `ScrollView` stayed behind the keyboard, and so did what was typed into it. Now the screen follows the cursor.
- iOS: number, decimal and phone keyboards have no return key, so `on_submit` of such a field never ran. A field with `on_submit` or `return_key` has a button for it above the keyboard now.
- Android: the Enter key of a real keyboard did not run `on_submit`, and put the cursor somewhere else instead.
- iOS, Android and web: a field that gets the cursor comes into view with its name above it and the mistake below it. Before, both could be cut off.

To change in your app: `Form`, the files and texts for a server, is called `FormData` now, and does the same. `Form` and `Field` are the new elements, so a component of yours with one of these names needs another.

To change for data: **Uxide reads and writes JSON with [uxv](https://docs.rs/uxv) and no longer with serde**, in requests, queries, `storage`, the database, native modules, procedures and jobs. Six crates fewer are in an app, and it is some 4 percent smaller. Run `cargo add uxv`, then:

- `#[derive(Uxv)]` in place of `Serialize, Deserialize`, and `#[uxv(…)]` in place of `#[serde(…)]`: `rename`, `rename_all`, `default`, `alias`, `skip`, `flatten`, `tag`, `untagged` and `other` are there with the same meaning. A type of another library that has only serde takes `#[uxv(text)]` or `#[uxv(with = a_module)]`.
- `uxv::json!` in place of `serde_json::json!`, and `json["name"].as_text()` in place of `as_str()`.
- In tests, `app.native_calls()` has the arguments in the order in which the function declares them, and no longer by the alphabet.
- `Sql::insert` names the columns in the order of the struct.
- Properties of [patchable components](https://docs.uxide.dev/guide/patches.html) take `#[derive(Uxv)]` too. A released app with patches needs a new build: the format has changed.

Data that is stored on a device stays readable.

To change in your server: give the types of procedures, subscriptions and their errors `#[derive(Uxv)]` in place of `Serialize, Deserialize`; `#[serde(default)]` is `#[uxv(default)]` there. A `match` on `rpc::Failed` needs an arm for `Invalid`. A wrong input is answered with 422 and not 400, and a field that a struct does not know is a mistake, unless the struct has `#[uxv(loose)]`.

To change in your app: `Notifications::show` with its five arguments is gone. Write `Notification::new(id, title, text).link("/orders/7").after(3600).show()`; `Notification` is in the prelude. In a test, `native_calls()` names it `Notifying.show`.

To change in your own Kotlin modules: `call.activity` fails when a message has started the app without a screen. Use the new `call.context` for what needs none.

## 0.10.1 (2026-12-31)

- **A change is there in half the time with `--hot`** in the iOS simulator, on Android and on the Mac: 0.8 seconds in an app with a large library, where it was 1.5 on iOS and 2.1 on Android, and 0.2 in a small one. The app is compiled once more at the start, and after that only what differs from it. (#209)

Fixed:

- On Android a row of a `List` with a `context_menu` or `on_long_press` in it is chosen with a tap, as elsewhere. The tap did nothing.
- A `Spinner` on Android has the color of secondary text of your theme, and not one of the system.
- What `spawn` creates after an `await` belongs to its screen, as what it creates before: signals, effects, `on_cleanup` and other tasks. Until now they went on after the screen was gone. Work that has to outlive its screen starts in a handler.
- When a test fails, or ends while something still waits, its message is shown and the other tests go on. In an app with a runtime of its own, such as tokio, that aborted them all.
- With `--hot` on a Mac, every change left 256 files in `target`. `uxide clean` deletes those that are there.
- When the first build with `--hot` has a mistake, the app starts once it is fixed. Until now the code was built and nothing started.
- An app that Xcode puts on an iPhone, from `uxide open ios`, is as small as one from `uxide run`: 58 MB instead of 118 for an app with a large library. It had the names of all functions in it, for a debugger. `UXIDE_NAMES = ""` under `[ios.build_settings]` brings them back. (#206)

## 0.10.0 (2026-12-31)

To change in your app:

- An `async` handler of `on_click`, `on_long_press` or `on_submit` does not start again while it still waits, so two quick taps do not create something twice. A signal that you have kept for that can go. Where every tap counts, write `on_click: move || spawn(…)`. (#205)
- `uxide build ios` and `uxide build android` optimize for a small size, as `build web` does. `[profile.release]` in your `Cargo.toml` wins: `opt-level = 3` brings back the old way. (#206)

New:

- **Much smaller builds**, without a setting. An app with a large library (matrix-sdk): the app for iOS 30 MB instead of 103, the APK 34 MB for one processor instead of 187 for three, the debug APK 62 MB instead of 833, and the app in the simulator 58 MB instead of 267. The names of functions stay out of the app and are kept beside it. (#206, #207)
- `--hot` on iOS, Android and the Mac takes less than half the time in an app with a large library: 1.5 s instead of 3.9 on iOS. (#209)
- `uxide clean` deletes old builds and leaves what crash reports need. `uxide doctor` says how much the builds take, and the other commands warn when the disk is nearly full. (#207)
- `uxide build android --arch arm64-v8a` makes an APK for one processor, and every build says how large the app is. (#206)
- `sign_in_at(address, redirect)` opens an address that a library has made in the window of the system for signing in. (#202)
- `max_lines` on a `TextInput` with `multiline`: it grows so far and then scrolls. (#199)

Fixed:

- Android: crates with C code, such as SQLite, build without `CC_…` and `AR_…` in the environment. (#196)
- iOS: a large `corner_radius` makes a pill, as elsewhere. (#197)
- iOS: a `multiline` field with `bare` begins with one line. (#199)
- iOS: a row of a `List` that gets another item in the middle of its own update no longer keeps the old content. (#198)
- Android: `dismiss(); push(…)` shows the new screen. (#200)
- Links with one slash, like `com.example.app:/signed-in`, open their screen. (#201)
- What a screen or a task held is dropped inside of your `Runtime`. (#203)
- A task that is still there at the end of a test no longer ends all tests. (#204)

## 0.9.0 (2026-12-30)

To change in your app:

- `uxide build windows` makes an installer only when you ask for it: write `uxide build windows --msi` where you need the `.msi` file. The command fails if it cannot make one.
- A setting under `[ios.build_settings]` that Uxide writes too now wins over that of Uxide; before, it had no effect. Take out what you do not mean. `PRODUCT_NAME`, `PRODUCT_MODULE_NAME`, `EXECUTABLE_NAME`, `INFOPLIST_FILE` and `SWIFT_VERSION` are refused, because the build needs them as they are. (#183)

New:

- `Biometrics::unlock_with_code(reason)` takes the code of the phone too, and `Biometrics::has_code()` says whether there is one: a lock that nobody is shut out of for good. (#180)
- `reduced_motion()` tells an app whether people want less motion, for movements of its own. In a test `app.set_reduced_motion(true)`. (#181)
- Permission texts for iOS in several languages: `[ios.info.pl]` beside `[ios.info]`. A missing one stops the build. (#182)
- `devices = ["iphone"]` under `[ios]` for an app that is not made for the iPad. (#183)

Fixed:

- `uxide build ios --archive` works for a team without a registered iPhone. (#184)
- An installer for Windows that could not be made left a folder `….parts` behind.

## 0.8.1 (2026-12-30)

New:

- `uxide build windows` makes an installer too, an `.msi` file: the app gets into the Start menu and the list of installed apps, where people can remove it, and a newer version takes the place of the older one. It asks for no administrator, and nothing has to be installed to build it. The [guide](https://docs.uxide.dev/guide/windows.html#the-installer) says more.

## 0.8.0 (2026-12-30)

To change in your app:

- `[desktop]` in `uxide.toml` is gone. Its keys, `width`, `height`, `min_width` and `min_height`, stand under each target that has a window: `[mac]`, `[gtk]` and `[windows]`.
- `uxide_desktop` in the `Cargo.toml` of an app with a server is now two names: write `uxide_gtk, uxide_windows` in its place. With the old one the crates of the server get into an app for Linux.

New:

- Apps for Windows 11 with the views of WinUI 3: `uxide run windows` opens the app in a window, and `uxide build windows` makes a folder and a `.zip` to give away. Rust is all that a developer has to install. The [guide](https://docs.uxide.dev/guide/windows.html) says what is there and what is not. (#139)
- `uxide run windows --hot`: the new version starts in the place of the old one and goes on with its state. (#139)
- `[windows]` in `uxide.toml`, with the sizes of the window and `developer`.
- A component without a body can be for Windows, for Linux or for both: `#[component(gtk, windows)]`, with a file in the folder of each.

## 0.7.1 (2026-12-29)

Fixed:

- `uxide test mac`: a tap or a long press got lost when somebody moved the mouse meanwhile. The app no longer hears of the real pointer during a test.
- `Headless`: a database of `use_database` answers after every event, also after `set_active`, `set_state`, `resize`, `set_text_scale`, `open_link`, `back`, `swipe_away_sheet`, `reload` and `advance`. (#176)

## 0.7.0 (2026-12-29)

0.6.0 is not on crates.io, so [what is new in it](https://github.com/k18k/uxide/blob/main/CHANGELOG.md#060-2026-12-29) comes with this version too: the preview on a phone from a QR code, hot reload everywhere, and `uxide run` that starts the server.

To change in your app:

- An app with 0.5 gets no patches that are made with this version. Send it a new version through the stores first.

- The server of an app has a new shape, and the one before is gone: `#[endpoint]`, `#[endpoints]` with `Handlers`, `serve_in`, `Layer`, `query_endpoint`, `mutation_endpoint` and `stream_endpoint`. There is no way to keep both. The [guide](https://docs.uxide.dev/guide/server.html) shows the new one. (#172)
- What belongs to it is in `uxide::rpc` and no longer in the prelude: `rpc::Refusal`, `rpc::Topic`, `rpc::Failed`, `rpc::Service`.

New:

- `#[rpc::query]`, `#[rpc::mutation]` and `#[rpc::subscription]`: a procedure is one `async fn` with its body, its name is its address, and the app calls it. `rpc::router!` names them all, and a call of one that is not there does not compile. (#172)
- The type of the first argument chooses the checks: `#[rpc::middleware]` makes a `Session`, and a procedure that takes one passes through it by itself.
- One `rpc::Result`: `?` on any error, a `Refusal`, and an error of the procedure's own that reaches the app with its type.
- Nothing of a body, a middleware or a crate of the server gets into the app. The target decides it, and a test looks into the apps for iOS, macOS, Android and the web.
- `query`, `mutation` and `subscription` of `uxide::rpc` take the function, and so does `invalidate(api::todos::list)`.
- Every call is a `POST` with JSON, subscriptions too, also in a browser.
- `alert` takes anything that can be shown, such as an error: `alert("Not saved", &error)`.
- `uxide test android` leads the addresses under `[run.env]` to your computer, as `uxide run` does.

Fixed:

- `uxide build gtk --arch` loads the libraries again when a connection breaks.

## 0.6.0 (2026-12-29)

Not on crates.io: 0.7.0 came on the same day and has all of this but the server, which got its new shape there.

To change in your app:

- `serve_in` returns a `Handler` that knows its endpoint. `Service::new().on(…)` takes it as before; a type that you have written out, such as `Vec<Handler>`, no longer fits.
- An app with 0.5 gets no patches that are made with this version. Send it a new version through the stores first.

New:

- [What works where](https://docs.uxide.dev/reference/support.html): a table of every element, module and command for each platform, with how it was tried, and which gaps will stay.
- `width` and `height` under `[desktop]`: how large the window of a desktop app is at the first start.
- The examples run on computers too, and `folio` on phones.
- `spans` of a `Text` have their looks on Android and the web too, and `font` of a `TextInput` works there.
- A phone no longer loads the packages of a patch that it has already.
- A server that has forgotten an endpoint does not compile: put `#[endpoints]` on the module with the descriptions, and give each a handler in `api::Handlers { … }.service()`. `Service::new().on(…)` stays for a server that answers only a part. (#159)
- `mutation_async` for a change with several steps, such as signing in, and `mutation_endpoint` for an `#[endpoint]`. Both have `pending()` and `error()`. (#164)
- `Switch` and `Checkbox`: `checked` with `on_change` for something that is saved elsewhere. The switch moves when it is saved. (#163)
- `Database`: `Sql::insert` and `Sql::insert_or_replace` write a struct, and `read` gives a `bool` back, also in structs. (#162)
- `Headless`: `use_database()` runs `Database` in a real SQLite. (#165)
- `uxide run web --hot` and `uxide run gtk --hot`: hot reload on every platform. The web page loads again and goes on with its state and its open screens; on Linux the window stays. And everywhere a signal with a type of your own keeps its value if the type has `Serialize` and `Deserialize`.
- `uxide run` starts the server of a full-stack app too, on every platform, and starts it again when its code has changed. If its port is taken, the next free one will do, and the app is told. `server` under `[run]` names one in a package of its own.
- [`uxide run --preview`](https://docs.uxide.dev/guide/preview.html): your app on a phone from a QR code, with native views and without a build for that phone. Changes load by themselves, and the app keeps its state, also on an iPhone. `uxide preview install` puts the app that scans the code on your phone. Tried in simulators and emulators, not on phones yet. (#157)
- `Tabs`, `Stack` and `routes` work inside of a patchable component.
- `uxide test mac` runs the tests of an app in a window that nobody sees.

Fixed:

- An `if`, `match` or `for` no longer stops following a signal that something inside of it changes while it is built, such as an `effect` in a row that writes into the list.
- Linux: a text with `selectable` was marked as a whole when the window opened.
- Linux: `max_lines` counted the lines of each paragraph. Now it is the whole text, as elsewhere.
- iOS: a `Switch` in a column took its whole width, so a touch in the middle of it, as VoiceOver sends one, changed nothing.
- iOS, Android: a tap beside a text field closes the keyboard. One on a button or a row does not, so whoever sends a message can go on typing.
- macOS 26: at the very first start of an app its window did not have the size and the smallest size from `[desktop]`, nor its title, and `before_close` was not asked.
- macOS: `asset(…)` and `read_asset` did not find the files of the app.
- Web: after a long press the `on_click` of the same element ran too, when the finger was lifted later than a moment after it.
- iOS and macOS: with `on_key` or `shortcut` an empty view was put where SwiftUI allows none, and UIKit complained.
- `Headless`: a button is found by its `label` too, as on a screen.
- `uxide test ios`: `tap` finds an element in a window that does not fill the screen.
- `uxide test`: `tap` answers a dialog in a browser too, and `back` leaves the screen on Android also while the keyboard is open.

## 0.5.0 (2026-12-28)

New:

- [Desktop apps for macOS](https://docs.uxide.dev/guide/desktop.html#macos) with the controls of the Mac: `uxide run mac` opens the app in a window, also with `--watch` and `--hot`, and `uxide build mac` makes an image for Macs with processors from Apple and Intel, signed and shown to Apple if there is a team. Shortcuts stand in the menu bar. `mac` is a target of its own. Not tried: signing with a team, the App Store, and modules such as the camera.
- `[desktop]` in `uxide.toml`: how small people can make the window. `shortcut_label("Ctrl+S")`: `⌘S` or `Ctrl+S`, as the user knows it.
- [Desktop apps for Linux](https://docs.uxide.dev/guide/desktop.html) with the widgets of GTK 4: `uxide run gtk` opens the app in a window, and `uxide build gtk` makes packages for Debian and Ubuntu, Fedora and openSUSE, and Arch, and a manifest for Flatpak, for `x86_64`, `aarch64` and `armv7` with `--arch`. It is tried on virtual screens only. A server and a desktop app are [separate builds](https://docs.uxide.dev/contributing/architecture.html#a-server-and-a-desktop-app-are-separate-builds); nothing changes for servers and tests.
- [Components for some targets](https://docs.uxide.dev/guide/targets.html): `#[component(ios, android)]` or `#[component(not(web))]`. The compiler refuses such a component elsewhere, unless `Name {} else { … }` says what takes its place. `#[component(gtk)]` without a body, and `gtk` in `#[native_module]`, take a native half in Rust from the folder `gtk`.
- `Split`: two areas with a line between them that the user drags. `IconButton`: a button that is only an icon. `Handler`: a handler as a property of your own component.
- `spans` of a `Text` gives its parts colors, weights and fonts of their own, and `font` a `TextInput` its font: on iOS, macOS and Linux for now, see the roadmap.
- `Request::start` returns something to `cancel()` the request with. iOS, macOS and Linux close the connection.
- `Folders`: works in a folder that the user has chosen, everywhere but in a browser.
- `window_title`, `before_close` and `close_window`: the title of the window, and what happens before it closes. Only on macOS and Linux.
- A `TextInput` with `multiline` and `grow` or a `height` scrolls in itself on iOS, macOS and Linux.
- The examples `courier`, an app that tries the API of a server, and `folio`, notes in Markdown.
- A text in a `Canvas` takes a `font`, and `Shape::bounds()` says how large a shape or a text is, so that a box fits around it. Patches that are made with this version do not go to apps with 0.4.1.
- `"monospace"` is a font on Android and the web too.
- `uxide build android --test-key` makes an optimized APK that a phone installs, without a key of your own. `UXIDE_KEYSTORE` and `UXIDE_KEY_ALIAS` name another key than `uxide.toml`.

Fixed:

- Android: `Database` deleted a damaged file and went on with an empty one. Now every call is an error, and the file stays.
- A Swift or Kotlin file that was deleted from `ios/` or `android/` stayed in the generated project and was still compiled.
- `if let … = f()` and `match f()` in `ux!` no longer set off `clippy::redundant_closure`.

## 0.4.1 (2026-12-28)

New:

- [Patches](https://docs.uxide.dev/guide/patches.html): components with `#[component(patchable)]` can be corrected in an app that is in the stores already. `uxide patch ios android` makes and signs the files for any server, and refuses what does not fit a released version. A broken patch gives its place to the one before it. Only an app with the feature `patchable` contains anything of it. Tried in simulators and emulators, not on phones, and no store has reviewed such an app yet.

Fixed:

- `uxide test android` waited forever for an app that keeps the splash screen until a request is answered, because only the test could answer it.

## 0.4.0 (2026-12-27)

To change in your app:

- `serve` and `serve_with` of an `endpoint` give a warning, because they do not say who may call it: write `todo::serve_in(&public, async |(), id| …)` with `let public = Layer::new();`. What reads the headers of a request belongs into a [step](https://docs.uxide.dev/guide/server.html#the-server).
- An `endpoint` that is described with `-> Result<Post, PostError>` gives `PostError` to the app as `Failed::Refused`, and its handler returns `Ok(Err(…))`.
- A release build sends nothing to the server of `http::set_base_url` if its address begins with `http://`, unless the server is on the device itself. For one in a network of your own there is `http::allow_unencrypted()`.
- A `Refusal` is not an `Error` any more, so that `?` can turn every error into one. Make it with `Refusal::new`.
- Two handlers for the same address in a `Service` end the server at its start. Only the first one ever answered.

New:

- Layers for the endpoints of a server: steps with a typed context, such as `signed_in`, stand before the handlers. A handler that wants a `Session` does not compile without the step that makes one. `Layer::with` hands every handler the database.
- Errors with types: the app matches on `Failed::Refused(PostError::TitleTaken)`. An app that does not know an error yet gets its text.
- Streams: `#[endpoint(STREAM, "/posts/new")]` on the server and `stream_endpoint` in the app. After a lost connection the server sends what was missed.
- `uxide::server::run_blocking(service, "127.0.0.1:8080")` puts a `Service` on the network, with the feature `server`. Slow or silent connections cannot hold it up, and it ends without cutting off open requests. `uxide new --template server` uses it, in place of axum.
- `Service` has limits for the size of a request, the time for an answer and the number of open streams, and `merge`, `nest` and `allow_origin`. A panic or an error in a handler goes to the log of the server, and the app hears only that something went wrong.
- `AnswerOf<add_post>` and `ErrorOf<add_post>` name the types of an endpoint.
- The guide has a page on [PDF documents](https://docs.uxide.dev/guide/pdf.html) in an app and on its server, made with the crate [uxpdf](https://docs.uxide.dev/uxpdf/).
- The guide has a page on [sessions](https://docs.uxide.dev/guide/sessions.html) with signing in and out written out, and says [which changes](https://docs.uxide.dev/guide/server.html#apps-that-are-not-updated) of a description older apps survive.

Fixed:

- **Android sent a `POST`, `PUT`, `PATCH` or `DELETE` up to four times** when the connection broke before the answer. The system did that by itself, also when the server had done its work. Now each is sent once, and the app gets the error. Update an app that orders or pays something.
- `query_endpoint` shows the message of the server's `Refusal`. It was "The server answered 404".
- The server that `uxide new --template server` creates lets a web app send `Authorization`, which browsers refused.

## 0.3.0 (2026-12-27)

To change in your app (`uxide upgrade` takes the new version):

- `Lottie` is an element now. A component of your own with this name needs another one.
- An attribute on a property of a component, such as `#[prop(optional)]`, is an error. It had no effect.

New:

- The project has a [logo](https://github.com/k18k/uxide/tree/main/assets/logo). An app that names no icon gets a plain gray one instead of a `U`.
- `Database::encrypted("records.db")` is a database that nobody can read from a copy of the app's files: SQLCipher encrypts it, with a key that the Keychain or the Keystore keeps. `encrypt_from` moves a plain database into it. Only an app that calls it contains SQLCipher.
- `Scanner` reads codes on Android too, with the library ZXing, whose license your app has to [mention](https://docs.uxide.dev/guide/media.html#scanning-codes). An `.or(…)` you wrote for Android still compiles. `Scanner::scan_only` looks for some kinds of codes only.
- Android: `Permission::access` answers `Denied` also after the user has refused a module that asks by itself, such as `Scanner`. An app that uses the camera stays visible in Google Play for devices without one.
- `Lottie` plays the animations that designers hand over, in JSON or as `.lottie`: once or again and again, faster or slower, or moved by the app with `progress`. The library for it is only in an app that uses the element.
- Android: the controls of a `Video` have picture in picture, as on iOS and in browsers.
- `on_next` and `on_previous` on a player show buttons for another title on the lock screen, in the notification and in browsers.
- Messages from a server: `Notifications::register` gives the token of Apple, Firebase or the browser, `on_token` hears of every later one, `on_message` of messages while the app is in front, and a tap opens the app at the link in the message. `google_services` under `[android]` and `push_key` under `[web]` in `uxide.toml` set it up; the [guide](https://docs.uxide.dev/guide/push.html) has the steps and a sender in Rust. Only an app that calls it contains any of it.
- The documentation has [measurements](https://docs.uxide.dev/contributing/measurements.html) of the same app made with Uxide and with Expo, with the scripts to repeat them on your phone, and says where Expo is ahead.
- The documentation has a page on [what is different from Dioxus, Leptos and React Native](https://docs.uxide.dev/guide/differences.html), a [quick reference](https://docs.uxide.dev/reference/quick.html) with everything in tables, and a list of all [errors](https://docs.uxide.dev/reference/errors.html) with their fixes.

Fixed:

- A constant can be shown in a text: `"{count} of {MOST}"`. The compiler complained about a pattern.
- When the `uxide` command and the app have different versions, an error that comes from that says so.
- Changing a signal inside of its own `with`, or reading it inside of its own `update`, says so and names the line in your code.
- Using a signal on another thread, as in `background(move || count.get())`, says so. `set` did nothing there, without a word.
- A `///` comment on a property of a component is kept, and an editor shows it.

## 0.2.0 (2026-12-26)

To change in your app (`uxide upgrade` takes the new version):

- `Slider`, `Select`, `Segments`, `RadioGroup`, `Checkbox`, `ProgressBar` and `Video` are elements now. A component of your own with one of these names needs another one.
- `header_action` returns the button, so an `if` around it needs a semicolon after it.
- In code that reads a `Frame`, `width`, `height`, `min_width` and `max_width` are a `Prop`.
- Headers set with `http::set_header` go only to the server of `http::set_base_url`. A request to another server that needs them sets them with `.header(…)`.

New:

- `uxide::location`, `uxide::contacts` and `uxide::calls` are a part of `uxide`: where the user is, choosing somebody from the contacts, and voice and video calls. The crates `uxide-location`, `uxide-contacts` and `uxide-calls` are gone from the repository; they were never on crates.io.
- `columns` and `gap` on a `List` show its items side by side.
- `bare` on a `TextInput` leaves only the text, for a field with your own look, and `weight` makes it bold.
- `header_action(…).leading()` puts a button at the start of the title bar, and `.destructive()` shows it in red.
- `format::ago` writes "4 minutes ago", "yesterday" or "in 3 weeks" in the language of the app.
- `flip` turns an element like a card.
- `width`, `height`, `min_width` and `max_width` can follow signals: `width: move || window_size().width / 2.0`.
- `spin` and `pulse` turn an element, or let it fade and come back, without an end.
- `background_job` does a long computation that says how far it is and can be stopped, in browsers too: there it runs in a worker, and the screen does not stand still.
- `Slider`, `Select`, `Segments`, `RadioGroup`, `Checkbox` and `ProgressBar`: the controls of each platform.
- `menu` and `context_menu` open a menu of the system on a tap, or on a long press or a right click.
- `shortcut("Ctrl+S", "Save", …)` and `on_key` hear a real keyboard, in browsers, on an iPad and on Android. `press_key` presses one in tests.
- `on_frame` and `next_frame` run code once for each frame the screen shows.
- `background` shares a few threads instead of starting one for each computation. A thread that calls `main_thread().run(…)` all the time no longer holds up the screen.
- Tests: `click` presses whatever has the text, not only a `Button`, and `timestamp()` works without an app.
- iOS: every app has a privacy manifest with the reasons Apple asks for, made from what Uxide and the modules in the app use. `[ios.privacy]` in `uxide.toml` adds yours, and a release build says which ones are missing.
- `[splash]` in `uxide.toml`: a picture and a color until the first screen is there, on iOS, Android and the web, also for dark mode. Without it, the icon. `keep_splash_while` keeps it until the first data has arrived.
- `uxide build web` puts a fingerprint into the names in `pkg/`, so that browsers can keep the files for ever, and writes the headers for Netlify and Cloudflare Pages. The page shows how much of the app has arrived. If you have `brotli`, there are `.br` files. `app.js` and `uxide.js` are in `pkg/` now.
- Variants: `[variant.staging]` in `uxide.toml` gives another build of the app its own id, name, icon and server, and `--variant staging` runs, builds and submits it. The workflow of `uxide ci github` builds the variant that a tag like `v1.2.0-staging` names.
- `app_value!("server")` builds a value from `[values]` in `uxide.toml` into the app. `app_info()` knows the `variant`.
- `uxide new --template tabs`, `sign-in` or `server` starts with more than one screen: tabs with addresses, an area that opens after signing in, or a list with details and its server in Rust.
- `uxide upgrade` takes the newest version: of the command, in `Cargo.toml` and in the workflow. It writes new names into your code where a version has changed them.
- `keep_screen_on` and `lock_orientation` hold for as long as the component that calls them is shown. `ask_for_review` shows the system's window on iOS.
- `on_screen` hears of every screen that the user sees, with its route, for analytics. `Permission::Tracking` asks the question of App Tracking Transparency on iOS. A `Route` you have written by hand may get a `pattern`.
- `sign_in` signs the user in at any OAuth 2 provider, in the browser of the system, with PKCE and a checked state. `Tokens` can be exchanged, kept and renewed. `AppleSignIn` shows the window of iOS.
- `Video` shows a film and `player` plays films and sounds, with position, speed, full screen, and `keep_playing` for the lock screen. `play_sound` is for short ones, `record_audio` records, and `Scanner` reads QR codes and barcodes on iOS and in browsers based on Chromium.

Fixed:

- `push` from a `cover` goes to its own `Stack`, also when a sheet is open under it. The screens pushed in a cover end with it.
- Android: the back button leaves a screen that was pushed in a `cover`, and a touch that a screen does not want no longer reaches the screen below it.
- `uxide run web` gave out any file of the computer that it could read to who asked for its full path; with `--phone` to everyone in the network.
- Headers set with `http::set_header`, such as the token of the user, go only to the server of `http::set_base_url`. They were sent to every server. Without a base address they still are.
- iOS: a `Stack` can be anywhere: in a sheet, beside a sidebar of your own. It showed an error message.
- Web: a sheet with a `Stack` has a height. On Android and the web `push` still works after such a sheet has closed.
- Android: the keyboard closes with the screen it was opened on. It stayed, for the first field of the screen below.
- Web: a `List` whose rows differ in height keeps its place while it scrolls, and `to_row` finds the row.
- Web: a child with `grow` and round corners is no longer lower than what is in it.
- The documentation of `plain` on a `TextInput` says what it does.
- Android: the app's library works on phones with memory pages of 16 KB, which Google Play wants, also with NDK 27 and older. With those, updates would have been refused from February 2027. A release build names libraries of others that do not.
- `uxide run web` gives out parts of a file, without which a browser cannot move through a film and Safari does not play it.
- `uxide run android --env` works on Android 17 also when the app was open before.

## 0.1.2 (2026-12-25)

New:

- Async code without a runtime: `on_click: async move || { … }`, `spawn`, `sleep`, `background` for work on another thread, `query_async`, and `answer` for anything with a callback. `set_runtime` adds tokio or another runtime, and `main_thread()` brings values back from any thread. Requests, dialogs and native calls can be awaited.
- `Canvas` for charts and drawings, drawn natively: Core Graphics, Android's `Canvas`, SVG. A component of your own with this name needs another one.
- `socket`, `socket_text` and `socket_bytes`: WebSockets that connect again by themselves.
- Every module of Uxide has a place of its own: `uxide::camera`, `uxide::database`, `uxide::sockets` and others. The names in the prelude stay. The `uxide` command takes their native code from the version of `uxide` that the app uses.
- `Bytes` for binary values: in a `Database`, in a socket, and as arguments and answers of a native module of your own.
- `Database::migrate` brings the tables of an older version up to date.
- `on_return` runs when the user comes back to a screen.
- An `Image` shows a GIF or a WebP that moves, on iOS also an APNG.
- `Request::download` and `Request::upload` for large files, with progress, and `PickedFile::share` and `save`.
- `Request::put` and `Request::delete`, and `body` for one that is neither JSON nor a form.
- Gestures: `on_long_press`, `on_drag` and `on_pinch` on containers, `on_swipe` and `on_move` (another order by dragging) on a `List`, `on_refresh` on a `List` and a `ScrollView`.
- Pictures from the network are kept on the device as long as their server allows, shown without a connection, and decoded for their size on screen. `source` of an `Image` can follow a signal, and there is a `placeholder`. `clear_cache()` forgets pictures too.
- `disappear` for elements that go away, and `animate_layout` for containers whose children glide to new places.
- `min_width` and `max_width` on every element.
- See-through colors: `Color::Accent.alpha(0.15)`, `Color::rgba`, `Color::Clear`, and `custom_alpha` in a `Theme`. A `match` on `Color` without `_` needs new arms.
- Gradients: `background: Gradient::vertical([Color::Accent, Color::Clear])`, also for the shapes of a `Canvas`.
- A property takes a closure from a variable and a signal, `text: name`, and says what it wants when neither fits. `ux!` takes several elements side by side.
- `uxide doctor` says what is missing before the first build fails, and `uxide` warns when the command and the framework have different versions.
- `uxide run --env NAME=value`, and `[run.env]` in `uxide.toml`, for what `uxide::env` returns.
- `uxide run web --phone` shows a QR code that opens the app on a phone in the same network.
- `uxide new .` creates an app in a folder that exists.
- `uxide build web` builds for a small size and says what it is. A new app has 0.3 MB of code instead of 1.5. The site is in `web-release` now, so it no longer replaces what `uxide run web` serves.
- `Sheet::open` returns a handle: close that sheet, hear who closed it with `on_dismiss`, or keep it open with `modal`.
- `t!("cart.items", count: 3)` for texts in several languages, from files in `texts/`. A forgotten translation or plural form stops the build. `Plural::of` works without files.
- `format::{number, currency, compact, percent, date, time, …}` write as the user is used to: `12 345,67 zł`, `25 gru 2026`.
- An app in Arabic or Hebrew is laid out from right to left also when the phone is in another language. `Headless::mount_in` tests it.
- `id` under `[ios]` and `[android]` in `uxide.toml`, for an app that is in the stores with two ids.
- `uxide run android --hot`: hot reload on Android, on emulators and phones. On both platforms pushed screens with an address open again, with what was typed into them.
- Editors complete properties, values, elements and your own components inside `ux!` while the code is half written. Every property has a documentation.
- `uxide fmt` formats the inside of `ux!` too, also when an editor saves a file.
- `#[endpoint(GET, "/todos/{id}")]` describes an address of a server once, with its types, for `query_endpoint` in the app and a `Service` in a server written in Rust.
- The first crates with native code: `uxide-location`, `uxide-contacts` and `uxide-calls` (voice and video over WebRTC). `uxide new --module` creates one of your own.
- `languages` in `uxide.toml`, and `language()` for the one to use. Calendars and other screens of iOS follow it. "Back", "Cancel" and "OK" are in the language of the app; `set_words` changes them.
- A component from another module needs one import, without its `…Props`. Its properties are a struct with its name, so rename a component that is called like one of your types.
- `cover` shows a screen over the whole app, such as a lock, and keeps what is under it. `app_state()` tells the background from being covered for a moment.
- `disabled` for containers with `on_click`, and `selectable` for a `Text`.
- `stored` makes a value that is not `Copy` usable in several branches and handlers.
- `Response::header`, and `timestamp()` for the time of day on every platform. Code that builds a `Response` itself uses `Response::new` now.
- `uxide build ios --archive`, `uxide build android --bundle` and `uxide submit` sign the app and upload it, without Xcode or Android Studio. `uxide ci github` writes a workflow that does it for every tag.
- `on_crash_report` hands over what went wrong the last time, and `uxide symbolicate` names the functions and lines. Release builds for phones are smaller, because the names are kept next to them.
- `load_flags`, `flag`, `flag_value`, `update_required` and `open_store` turn things off, or ask for an update, with a file on any server. `app_info()` has the version and the build.
- `uxide run --inspect` shows the elements and signals of the running app in your browser: point at an element to see where it comes from and what it follows, and read what has changed why.
- `uxide test ios android web` runs the tests in a module with `#[uxide::tests]` on real views, with real touches; `cargo test` runs the same tests without a device.
- `WebView` shows a page from the network, from a text or from the app, and talks with it.
- `assets` in `uxide.toml` names a folder that ships with the app; `asset` and `read_asset` find its files.
- `Permission::Microphone.ask(…)` and `.access()` for the camera, microphone, location, contacts, photos and notifications, and `open_app_settings`.
- `Biometrics` for Face ID and fingerprints, and `GuardedSecrets` for values that the system gives out only after them.
- `Native::on_event` gets anything a native element reports.
- Swift packages, frameworks and entitlements for iOS in `uxide.toml`, and in crates with native code.
- `Secrets` work in browsers too, encrypted with a key that cannot be read out. If your app kept the secret in `storage` there with `.or(…)`, its users sign in once more.
- `data_dir()` and `cache_dir()` for crates that keep files of their own.
- An app contains only the elements it uses: the smallest one for the web is 18% smaller, 264 kB before compression.
- An app contains only the modules it calls. Without `take_photo` there is no code for the camera in it, and no permission for notifications without `Notifications`. `uxide build` says what it left out.
- `row_padding` and `separators` on a `List`.
- Buttons in the title bar, `action` on a `Stack` and `header_action` in a pushed screen, and titles that follow signals: `title: move || …` and `set_title`.
- `element_ref()` lets a native module act on a built-in element: `call.view("view")`.
- `stick_to_end` keeps the newest message of a chat in view, and `scroll_handle()` scrolls a `ScrollView` or a `List` from code.
- `focus_handle()`, `on_focus`, `on_blur` and `return_key` for a `TextInput`, `keyboard_visible()` and `hide_keyboard()`.
- `Row { wrap: true }` breaks into lines. `shadow`, `border_top` and the other sides, `corner_radius_top` and `corner_radius_bottom`.
- Texts follow the size set in the system on iOS and in browsers too, and everywhere at once when it changes. `text_scale()` tells it, `max_scale` limits it.
- The compiler warns about buttons and text fields without a name for screen readers. `app.unnamed_controls()` finds them in tests.
- Documentation: a tutorial, "Coming from React", and "Moving an Expo app" with a skill for coding agents.

Fixed:

- Android: notifications planned for later come also after the phone has restarted.
- iOS: a screen or sheet that was closed ends. Its effects, timers, `every` and connections went on until the app was closed, and it stayed in memory.
- iOS: a page given to a `WebView` as `html` has the width of the phone also without a `viewport`.
- Web: a `WebView` with `media` and a page of the app gets the camera and the microphone in Chromium.
- iOS: VoiceOver reads the placeholder of a `TextInput` with `multiline`, and `uxide test` finds it by that name.
- `uxide test web` can tap an `Icon`. Such a test never ended.
- `env`, `locale` and others work in `main`, before `launch`. On iOS and the web the app did not start.
- `uxide run` and `uxide build` show what cargo is compiling, on every platform. `--verbose` shows the rest.
- iOS and Android place the children of containers by the same rules as a browser now. On iOS a column of texts in a `Row` is as wide as its longest text and its texts wrap, and a low child no longer cuts off a high one beside it. On Android a text after a long one in a `Row` is shown.
- Tests see what the user sees: only the selected tab, and pushed screens belong to their `Stack`. A test that looked into another tab calls `app.select_tab("Title")` first.
- iOS: a sheet is as tall as its content and scrolls when there is more. Opening one right after closing another works.
- iOS: rows of a `List` grow with their text, and the background behind the list shows.
- Android: a `View` with `grow` fills the screen also where nothing in it scrolls. Web: columns whose children grow behave as on phones.
- The accent color reaches text fields on Android and the pickers for dates and times. The line of a field follows dark mode, and the placeholder of a `secure` one has the normal font.
- iOS: texts in a `Row` with the default `align` are at the top, as on the other platforms, and no longer in the middle. Rows of a `List` have the same space around them everywhere.
- Web: `width` and `height` count for a container with a `ScrollView` or a `List` in it. Short texts in a `Row` are not broken within a word.
- Android: a `Row` with `Justify::SpaceBetween` is shown, and a stretched child is no longer cut off beside one with a fixed height.
- Android: a border around round corners is as wide as you asked, not half of it.
- Android: the buttons of dialogs keep the capitals you wrote.
- Android 17: an app started with `uxide run` reaches a server on your computer. The system asks for a permission now.

## 0.1.1 (2026-12-25)

New:

- `label` and `selected` for screen readers. A container with `on_click` is one button that says the texts in it.
- `pick_date` and `pick_time` with the types `Date` and `Time`.
- `share_file` and `save_file`.
- `Database`: SQLite on iOS and Android.
- `Dialog`, with your own buttons and a red one for what cannot be undone.
- `Native` elements take `data`: anything serde writes.
- `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start` and `padding_end`.
- `pop_to_root`, and `font_size` for `TextInput`.
- `uxide.toml`: `orientation` under `[app]`, `internet` and `manifest` under `[android]`.
- `uxide run android --device`. With several devices connected it no longer chooses one by itself.

Fixed:

- `grow` works inside `if`, `match` and `for` in a `Row`.
- Nodes from an `{expression}` in an `if` or `match` keep the `gap` of the container.
- `#[uxide::main]` on a component is an error with an explanation instead of a crash at the start.
- iOS: taps on a `View` or `Row` inside a tappable container count.
- iOS: a `Row` inside a `Row` is as wide as its content, and shares of the space are exact beside a text.
- iOS: the swipe back works with `hide_header`.
- iOS: a `ScrollView` scrolls when the finger rests on a tappable row or a button first.
- iOS: a multiline `TextInput` shows its `placeholder`, and a `View` with a `height` keeps its content at the top.
- iOS: borders follow the change between light and dark, dialogs and sheets follow `set_theme_mode`, and text fields use the theme's font.
- Android: `Keyboard::Decimal` accepts a comma, and dialogs follow the dark mode of the app.
- Tests: the cleanup of a closed `Headless` app no longer panics when it calls native code.

## 0.1.0 (2026-12-25)

The first release.

- `uxide`: signals bound directly to native views, the built-in elements, navigation, queries and mutations, context, theme, and backends for iOS (UIKit), Android (Android views), the web (DOM) and tests without a screen (`headless`).
- A [documentation site](https://docs.uxide.dev/) with tested examples.
- `skills/uxide`: a skill for coding agents, and an `AGENTS.md` in every new app.
- One app for phones and computers: `wide()`, `window_size()`, `Tabs` that become a sidebar, and `if` at the root of `ux!` for two different layouts.
- Addresses for screens with `#[derive(Route)]`, `routes` and `go`: links that open the app, and the browser's address bar, back and forward.
- Native modules: `#[native_module]` calls Swift, Kotlin and JavaScript from Rust. The compiler asks for a fallback on platforms without the module, and `uxide check` compiles for every platform in `app.platforms`.
- Photos, the camera and files (`pick_photo`, `take_photo`, `pick_file`), forms with files (`send_form`), `Secrets`, `Notifications` and `app_active`.
- `Image` has `alt`, `on_load` and `on_error`.
- `Layers` puts elements on top of each other. `offset_x`, `offset_y`, `scale`, `rotate`, `animate` and `appear` move them.
- A `key` in a `for` keeps the rows of items that did not change.
- `open_inspector()` shows the signals of a debug build.
- `uxide-macros`: `ux!`, `#[component]` and `#[uxide::main]`.
- `examples/`: `gallery`, `weather` and `tour`.
- `uxide-cli`: `uxide new`, `run`, `build` and `open`; projects generated from `uxide.toml`; `--watch` on every platform and `--hot` in the iOS simulator.
