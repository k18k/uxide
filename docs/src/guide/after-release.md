# A bug is live, what now?

This page says what helps when a released app has a mistake: switches to turn a part off, a way to ask for an update, and crash reports. Since 0.1.2.

The native part of an app cannot be changed after the store has it, only replaced. All three help, but they have to be in the app before the bug is. So do [patches](patches.md), which replace components that you have marked for it.

## Turn it off

Put a small file on any web server, or a file host such as GitHub Pages:

```json
{
  "flags": { "new-checkout": false, "items-per-page": 20 },
  "minimum_build": { "ios": 12, "android": 14 },
  "store": { "ios": "https://apps.apple.com/app/id123456789" }
}
```

The app loads it at the start, and reads it with a value for when the file says nothing:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    load_flags("https://example.com/app.json");
    ux! {
        View {
            if update_required() {
                Text { "This version is too old to go on." }
                Button { on_click: open_store, "Update" }
            } else if flag("new-checkout", true) {
                Text { "The new checkout" }
            } else {
                Text { "The old checkout" }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(App);
app.respond("https://example.com/app.json", Ok((200, r#"{ "flags": { "new-checkout": false } }"#)));
assert_eq!(app.texts(), ["The old checkout"]);
```

- `flag(name, default)` is for things that are on or off, `flag_value(name, default)` for numbers, texts and anything with `#[derive(Uxv)]`. Both follow the file.
- The last file is kept, so it also counts without a connection and right after the next start. The app looks again when the user comes back after ten minutes.
- An address of your own can answer differently for some users, for example for the first ten percent.

Put new and risky parts behind a flag, and remove it two releases later.

## Ask for an update

`update_required()` is true for a `build` lower than `minimum_build`, and `open_store()` opens the page of the app. Google Play is found by the app's id, the App Store needs its address in the file. Use it when an old version cannot work any more, since it locks people out.

Texts, prices and settings are better as data from your server, read with [`query`](data.md): then nothing has to be released at all.

## Crash reports

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    on_crash_report(|report| {
        // Your server, with the consent of the user.
        let request = Request::post("https://example.com/crashes").body("application/json", report.json);
        request.send(|_| {});
    });
    ux! { Text { "Hello" } }
}
# uxide::headless::Headless::mount(App);
```

At the next start the app gets what went wrong the last time: the message with the file and line of a panic, the address of the screen, the version, and whether the app has ended. Uxide sends nothing by itself.

A release build does not contain the names of your functions. `uxide build` keeps them in `target/uxide/<package>/symbols`, and with them a report tells the whole way to the panic:

```bash
uxide symbolicate report.json
```

```text
android, version 1.2.0 (14), screen "/orders/7"
panicked at src/orders.rs:19:46:
the total is wrong

  my_app::orders::total at src/orders.rs:19:46
  {closure#2} at src/orders.rs:52:31
```

Keep that folder for each version you ship. The report has all of Rust, and exceptions of Kotlin, Java and Objective-C. It does not have a trap in Swift, such as an unwrapped `nil`, damage by `unsafe` code, or the system ending the app. App Store Connect and the Play Console list those.

## Fix it fast

- **App Store:** a review usually takes a day or two. For a serious bug ask for an [expedited review](https://developer.apple.com/contact/app-store/?topic=expedite). With a phased release only some users get a version in its first week, and you can pause it.
- **Google Play:** release to a part of the users first and watch the crashes in the Play Console. A staged rollout can be halted.
- **Web:** upload the site again. Open pages get the new version when they are loaded again.

Replacing compiled code in an installed app is not planned: Apple does not allow it, and nobody would have reviewed or signed what runs. Code that an interpreter runs is allowed: mark a component as patchable, and a [patch](patches.md) can replace it. Since 0.4.1.
