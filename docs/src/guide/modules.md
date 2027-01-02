# Your own native code

This page shows how to call Swift, Kotlin or JavaScript from Rust, for what the device can do and Uxide cannot. It is about functions, like a payment library. Its example is a small version of the [`Biometrics`](permissions.md#face-id-and-fingerprints) that Uxide has. For something to look at, see [native elements](native.md).

## Describe it

```rust
use uxide::prelude::*;

#[native_module(ios, android)]
trait Biometrics {
    /// Shows Face ID or the fingerprint dialog.
    fn unlock(reason: String) -> bool;
}

#[component]
fn SignIn() -> impl IntoView {
    let open = signal(false);
    ux! {
        View {
            Button {
                on_click: move || Biometrics::unlock("Sign in").or(|| false).then(move |ok| open.set(ok)),
                "Unlock"
            }
            if open.get() { Text { "Welcome" } }
        }
    }
}

let app = uxide::headless::Headless::mount(SignIn);
app.click("Unlock");
app.reply_native("Biometrics.unlock", true);
assert_eq!(app.texts(), ["Welcome"]);
```

The list in `#[native_module(...)]` says which platforms you wrote the code for: `ios`, `android`, `web`, `gtk`, `windows` and `mac`. With `ios, mac` the Mac takes the Swift code of `ios/`; a file with the same name in `mac/` takes its place.

Arguments and answers can be numbers, texts, lists and types with `#[derive(Uxv)]`:

| The function returns | What you get |
|---|---|
| nothing | `Module::beep().run()` starts it |
| `T` | `.then(\|value\| ...)` runs with the answer |
| `Result<T, String>` | the same, when it may fail |
| `Events<T>` | `.each(\|value\| ...)` runs for every value, until the screen is closed |

## Platforms without the module

Face ID does not exist in a browser. If [the app is for](targets.md#the-platforms-of-an-app) a platform that is not on the module's list, the call needs a fallback. The compiler tells you so, also while you compile for another platform:

```text
error[E0277]: this does not work on `web`, and the app is for it
   |     Biometrics::unlock("Sign in").then(move |ok| open.set(ok));
   |                                   ^^^^ needs a fallback here
```

| Fallback | On a platform without the module |
|---|---|
| `.or(\|\| false)` | `then` gets this value |
| `.otherwise(\|\| push("Password", Password))` | this runs instead, and `then` does not |
| `.or_nothing()` | for `Events`: no values come |

A fallback is needed only for the platforms your app is for. An app with `#[uxide::main(ios)]` uses `Biometrics` without any, and so does a component with [`#[component(ios, android)]`](targets.md#a-component-with-a-list).

A crate without `#[uxide::main]` is a library, which does not know the app: there a call always needs a fallback, unless the module works everywhere. Or hand the call to the app. `List` stands for the platforms of whoever uses it:

```rust
use uxide::module::Call;
use uxide::prelude::*;

#[native_module(ios, android)]
pub trait Scale {
    fn weigh() -> f64;
}

pub fn weight<List>() -> Call<Scale, f64, List> {
    Scale::weigh()
}
```

## Write it

Each platform has its own folder next to `src/`. The names are those of the trait and its functions; `pick_photo` in Rust is `pickPhoto` in the other languages.

```swift
// ios/Biometrics.swift
import LocalAuthentication

@objc(Biometrics) final class Biometrics: NSObject {
    @objc func unlock(_ call: UxideCall) {
        LAContext().evaluatePolicy(.deviceOwnerAuthentication, localizedReason: call.string("reason")) { ok, _ in
            call.reply(ok)
        }
    }
}
```

```kotlin
// android/modules/Clock.kt
package modules

import dev.uxide.Call

class Clock {
    fun zone(call: Call) = call.reply(java.util.TimeZone.getDefault().id)
}
```

```js
// web/clock.js
uxide.modules.Clock = {
  zone() { return Intl.DateTimeFormat().resolvedOptions().timeZone; },
};
```

- **Arguments** come by name: `call.string("reason")`, `call.int`, `call.double`, `call.bool`. In JavaScript the function gets them as one object, `unlock({ reason })`.
- **Answer** with `call.reply(value)` or `call.fail("message")`, from any thread. JavaScript returns the value or a promise.
- **Events** call `reply` many times. `call.onCancel` runs when nobody listens any more: stop the sensor there. In JavaScript `call` is the second argument.
- **A Kotlin class of another package:** `#[native_module(android = "com.example.Clock")]`.
- **On Android** `call.permissions(...)` asks for permissions and `call.open(intent)` returns what another activity answers. **On iOS** `call.controller` is the screen to present something over.

Permissions, texts for `Info.plist` and libraries go into [`uxide.toml`](../reference/config.md).

## Act on an element

A module can work with one of the built-in elements. `element_ref()` gives it a name, and the function gets the native view. Since 0.1.2.

```rust
# #[uxide::main(ios, android, web)]
# fn start() {}
use uxide::prelude::*;

#[native_module(ios, android, web)]
trait Reader {
    fn flash_scroll_bar(view: ElementRef);
}

#[component]
fn Terms() -> impl IntoView {
    let terms = element_ref();
    ux! {
        View {
            ScrollView { element_ref: terms, Text { "A long text" } }
            Button { on_click: move || Reader::flash_scroll_bar(terms).run(), "Is there more?" }
        }
    }
}
```

```swift
@objc func flashScrollBar(_ call: UxideCall) {
    guard let scroll = call.view("view") as? UIScrollView else { return call.fail("not a scroll view") }
    scroll.flashScrollIndicators()
    call.reply()
}
```

In Kotlin it is `call.view("view")` too, and in JavaScript the argument is the element itself: `flashScrollBar({ view })`. Once the element is gone, the view is `nil`, `null` or `undefined`.

| Element | iOS | Android | Web |
|---|---|---|---|
| `ScrollView` | `UIScrollView` | `ScrollView` | `<div>` |
| `List` | `UITableView` | `ListView` | `<div>` |
| `TextInput` | `UITextField`, with `multiline` `UITextView` | `EditText` | `<input>`, `<textarea>` |
| `Image` | `UIImageView` | `ImageView` | `<img>` |
| `Text` | `UILabel` | `TextView` | `<div>` |

What is inside these views belongs to Uxide and may change.

## Share it as a crate

A crate can bring its native code along. `uxide new --module uxide-pedometer` creates one with an app to try it, and [Crates with native code](catalogue.md) lists those that exist. Since 0.1.2.

Put the `ios`, `android` and `web` folders next to its `Cargo.toml`, and list what the apps need:

```toml
[package.metadata.uxide]
android-permissions = ["android.permission.USE_BIOMETRIC"]
android-dependencies = ["androidx.biometric:biometric:1.1.0"]

ios-frameworks = ["LocalAuthentication"]

[package.metadata.uxide.ios-info]
NSFaceIDUsageDescription = "Sign in without a password"

[[package.metadata.uxide.ios-package]]
url = "https://github.com/example/WebRTC"
version = "125.0.0"
products = ["WebRTC"]
```

There are `ios-entitlements`, `ios-xcframework` and `ios-privacy` too, with the keys of [`uxide.toml`](../reference/config.md#ios). Since 0.2: `ios-privacy`. Two crates may use the same Swift package in the same version; otherwise `uxide` names both and stops.

An app only adds the crate with `cargo add`. Its own `uxide.toml` wins over the crate's `Info.plist` texts. In a crate, always set the Kotlin class with `android = "..."`, so that two crates cannot clash.

## Test it

`Headless` has no native code; the test answers instead.

| | |
|---|---|
| `native_calls()` | What was called: `Biometrics.unlock({"reason":"Sign in"})` |
| `reply_native("Biometrics.unlock", true)` | Answers, or sends one more event |
| `fail_native("Biometrics.unlock", "cancelled")` | Fails |
| `remove_module("Biometrics")` | Behaves like a platform without it, to test the fallback |
