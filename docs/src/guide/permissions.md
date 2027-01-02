# Permissions, Face ID and fingerprints

This page shows how to ask the user for a permission, and how to open something only for their face or finger. Since 0.1.2.

## Asking

`pick_photo`, `pick_file`, `take_photo` and `Notifications` ask by themselves when they need to. For native code of your own, or a `WebView` that makes calls, ask with `Permission`:

```rust
use uxide::prelude::*;

#[component]
fn Call(calling: Signal<bool>) -> impl IntoView {
    ux! {
        View {
            Button { on_click: move || Permission::Microphone.ask(move |granted| calling.set(granted)), "Call" }
            if Permission::Microphone.access() == Access::Denied {
                Text { "Calls need the microphone." }
                Button {
                    on_click: || open_app_settings().or(|| alert("No microphone", "Allow it in the browser.")).run(),
                    "Open Settings"
                }
            }
        }
    }
}

let calling = signal(false);
let app = uxide::headless::Headless::mount(move || ux! { Call { calling: calling } });
app.click("Call");
assert!(calling.get());
app.deny(Permission::Microphone);
assert_eq!(app.texts(), ["Calls need the microphone."]);
```

The system asks the user once. Later `ask` answers at once with what they said, and only the settings change it. `access()` is reactive and never asks:

| `Access` | |
|---|---|
| `Unknown` | The system has not answered yet, for a moment after the start |
| `NotAsked` | `ask` would show the question |
| `Granted` | Go ahead |
| `Denied` | Offer `open_app_settings()`; when the user comes back, `access()` is up to date |
| `Restricted` | Nobody can allow it, such as on a child's phone |

| `Permission` | Text for iOS, under `[ios.info]` in `uxide.toml` |
|---|---|
| `Camera` | `NSCameraUsageDescription` |
| `Microphone` | `NSMicrophoneUsageDescription` |
| `Location`, while the app is in front | `NSLocationWhenInUseUsageDescription` |
| `Contacts`, not in browsers | `NSContactsUsageDescription` |
| `Photos`, all of them | `NSPhotoLibraryUsageDescription` |
| `Notifications` | none |
| `Tracking`, only for [advertising across apps](analytics.md#app-tracking-transparency) | `NSUserTrackingUsageDescription`. Since 0.2. |

### In other languages

iOS shows these texts before people say yes, so write them in every language of the app. Since 0.9.

```toml
[app]
languages = ["en", "pl"]

[ios.info]
NSCameraUsageDescription = "Scan receipts"

[ios.info.pl]
NSCameraUsageDescription = "Skanowanie paragonów"
```

`[ios.info]` has the text of the first language, which people with any other language see too. Once one text has a translation, it needs one in each of `languages`: otherwise the command stops and names what is missing. `CFBundleDisplayName` in such a table is the name under the icon in that language. Android writes its questions itself.

### On each platform

Android's manifest gets the entries for the permissions your code asks for, and no others. `uxide build ios` says which texts are missing.

Android does not tell a "no" from a question that was never asked, so Uxide remembers that it has asked. Someone who allowed something only once is asked again the next time. Browsers, Linux and Windows have no page with the settings of an app. In an app for one of them the compiler asks what `open_app_settings` does there: a [fallback](modules.md#platforms-without-the-module), like the `.or(|| alert(…))` above. An app for iOS and Android alone writes `open_app_settings().run()`. On a Mac it opens the page that lists what each app may use.

In tests the user says yes. `app.deny(Permission::Camera)` and `app.grant(…)` change that, before or after the question.

## Face ID and fingerprints

```rust
use uxide::prelude::*;

#[component]
fn Lock(open: Signal<bool>) -> impl IntoView {
    ux! {
        Button {
            on_click: move || Biometrics::unlock("Unlock your notes", "Use the PIN").then(move |ok| open.set(ok)),
            "Unlock"
        }
    }
}

let open = signal(false);
let app = uxide::headless::Headless::mount(move || ux! { Lock { open: open } });
app.click("Unlock");
app.reply_native("Biometrics.unlock", true);
assert!(open.get());
```

The first text says why, the second is the button for another way in. `Biometrics::available()` answers whether there is a sensor that the user has set up. Browsers answer `false` to both. iOS wants `NSFaceIDUsageDescription`. Together with [`cover`](navigation.md) this makes a lock for the app.

### With the code of the phone

An app without a password of its own must not count on a finger alone: whoever removes their fingerprints, or whose sensor breaks, would never get in again. `unlock_with_code` asks for the owner of the phone: a face or a finger, or else the code that opens the phone. Since 0.9.

```rust
use uxide::prelude::*;

fn unlock(open: Signal<bool>) {
    Biometrics::unlock_with_code("Unlock your notes").then(move |ok| open.set(ok));
}
# let open = signal(false);
# let app = uxide::headless::Headless::mount(move || { unlock(open); "" });
# app.reply_native("Biometrics.unlockWithCode", true);
# assert!(open.get());
```

`Biometrics::has_code()` says whether the phone has a code at all. Offer the lock only then, and do not take `available()` for it: on iOS that is also `false` after a few wrong tries. Android before 10 shows the screen for the code without asking for a finger first. On a Mac it is the password of the user, on Windows the PIN of Windows Hello. Browsers and Linux answer `false` to both.

## Secrets behind a finger

`Biometrics` only answers yes or no, and your code decides what to show. When a value must stay closed without the user, let the system keep it: `GuardedSecrets` gives it out only after it has recognized them.

```rust
use uxide::prelude::*;

fn keep(key: String, problem: Signal<String>) {
    GuardedSecrets::set("notes", key).or(|| Err("not in a browser".into())).then(move |stored| {
        if let Err(reason) = stored {
            problem.set(reason);
        }
    });
}

fn open_notes(key: Signal<Option<String>>) {
    GuardedSecrets::get("notes", "Unlock your notes", "Cancel").or(|| None).then(move |found| key.set(found));
}
# let app = uxide::headless::Headless::mount(|| { keep("k".into(), signal(String::new())); open_notes(signal(None)); "" });
# assert_eq!(app.native_calls().len(), 2);
```

Storing asks nothing, reading does. The values are gone when the user adds or removes a face or a finger, or turns off the lock of the phone, so keep another way to the data. `GuardedSecrets::has("notes")` answers without asking.

| Platform | How |
|---|---|
| iOS | The Keychain, for the faces and fingers of now, on this device only |
| Android | Encrypted with a key of the Keystore that works once per fingerprint or strong face |
| Web | Not there: the call needs `.or(…)` |
