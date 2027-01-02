# macOS

This page shows how an app becomes a program for the Mac, with the controls of the Mac. Since 0.5. What every app in a window has stands in [Apps in a window](window.md).

<img src="../images/gallery-mac.jpg" alt="The gallery example in a window on a Mac">

An app for the Mac is built on a Mac, with Xcode, like one for the iPhone:

```bash
uxide run mac
uxide run mac --watch   # builds and starts again after every saved change
uxide run mac --hot     # loads the change into the running app, which keeps its state
```

It is made with Apple's Mac Catalyst: the views are those of iOS, drawn with the controls of the Mac. So your own Swift in `ios/` works there too, with `#[native_module(ios, mac)]`. `mac` is a [target](targets.md) of its own all the same, because a Mac has other hardware and other customs: `#[component(mac)]`, `#[component(not(mac))]` and `else` tell the two apart. A Swift file in `mac/` takes the place of the one with the same name in `ios/`.

The app has to say that it is for the Mac too, in [the list of its platforms](targets.md#the-platforms-of-an-app):

```rust
# use uxide::prelude::*;
# #[component]
# fn App() -> impl IntoView {
#     ux! { Text { "Hello" } }
# }
#[uxide::main(ios, android, web, mac)]
fn main() {
    uxide::launch(App);
}
```

## What the Mac adds

- Shortcuts with `Ctrl` or `Alt` in their keys stand in the File menu with their names, and `Ctrl` is `⌘`. The other menus are those of the system.
- The title and the buttons of the first `Stack` are in the bar of the window.
- The app is in a sandbox, as the App Store wants it: it reaches the network and its own files. Modules that need more, such as the camera or `Folders`, add the right to do it. `[mac.entitlements]` adds others.
- `Secrets` are in the Keychain, which is only for apps with a `team` under `[ios]`. Without one a build of `uxide run` keeps them in a plain file and says so; a build to ship gives an error instead.

## Ship it for the Mac

```bash
uxide build mac              # an image (.dmg) that people download from you
uxide build mac --archive    # signed for the App Store
uxide submit mac             # uploads it
```

The app runs on Macs with processors from Apple and from Intel. macOS opens an app from the internet only if Apple knows who made it and has looked at it. For that set `team` under `[ios]` to the id of your team in the Apple Developer Program, and the [three variables of a key](ship.md#ios) for App Store Connect: then `uxide build mac` signs the app, asks Apple, waits for the answer and puts it into the image. Without a team the image works on your Mac only.

Under [`[mac]`](../reference/config.md#mac) stands what differs from the iPhone, such as the category in the store.

## What is missing on a Mac

- [Patches](patches.md) do not work there. They are made for the phones.
- `uxide build mac` was tried without a team. Signing, the question to Apple and the App Store were not, for want of an account: tell us [what you find](https://github.com/k18k/uxide/issues/156).
- An app that checks itself in a window tries the elements, navigation, dialogs, menus, keys, requests, sockets, files, folders, databases, dates, formats, files in `assets`, films and `WebView`, and fails when UIKit complains about something. The camera, the microphone, location, contacts, notifications and Touch ID compile and were not tried.
