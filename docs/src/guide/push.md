# Messages from a server

This page shows how a server reaches a user whose app is closed, with a notification that opens the right screen. Since 0.3.

The server sends through the service of each system, which are Apple's, Google's Firebase, and that of each browser. Uxide gives you the token for them and adds no service of its own.

An app that only [plans notifications by itself](files.md#notifications) needs nothing of this page.

```rust
# #[uxide::main(ios, android, web)]
# fn start() {}
use uxide::notifications::{PushMessage, PushService, PushToken};
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    // The server needs every token: the first one, and those that replace it.
    Notifications::on_token(|token| {
        Request::post("https://example.com/devices").json(&token).send(|_| {});
    });
    let problem = signal(String::new());
    ux! {
        View {
            Button {
                on_click: async move || {
                    if let Err(reason) = Notifications::register().await {
                        problem.set(reason);
                    }
                },
                "Tell me when my order arrives"
            }
            Text { text: problem }
        }
    }
}

let app = uxide::headless::Headless::mount(App);
app.click("Tell me when my order arrives");
app.reply_native("Push.register", PushToken::new(PushService::Firebase, "abc"));
app.reply_native("Push.tokens", PushToken::new(PushService::Firebase, "abc"));
assert_eq!(app.pending_requests(), ["https://example.com/devices"]);
```

| | |
|---|---|
| `register()` | Asks the user and gives the token, or an error that says why there is none. Call it when the user can see what the messages are for, and in a browser from a handler of a tap. |
| `on_token(\|token\| …)` | Runs after `register`, once at every later start, and when the token changes. It never asks the user. Call it in the root component. |
| `on_message(\|message\| …)` | Runs with what comes [while the app is in front](#while-the-app-is-in-front) |
| `unregister()` | Gives the token back, for example when the user signs out |

After a no, only the settings help: `Permission::Notifications.access()` is `Denied` then, and [`open_app_settings`](permissions.md) leads there.

As JSON a token is `{"service": "fcm", "token": "…"}`. The `service` is `apns`, `apns-sandbox` for apps that Xcode or `uxide run` has installed, `fcm` or `web`. Keep both parts, together with the user: one user has several devices.

## Opening the right screen

A message has a `link`, one of the [addresses](navigation.md#addresses) of your app, such as `/orders/7`. A tap opens it, also when the app was closed. There is nothing to write for it beyond your `routes`.

## While the app is in front

The system shows a message then too. `on_message` hears of it and says whether it should:

```rust
use uxide::notifications::PushMessage;
use uxide::prelude::*;

#[component]
fn Chat() -> impl IntoView {
    Notifications::on_message(|message| {
        invalidate("chat"); // load what is new
        message.link.as_deref() != Some("/chat") // the user is looking at it already
    });
    ux! { Text { "Chat" } }
}

let app = uxide::headless::Headless::mount(Chat);
let message = PushMessage { title: "Ann".into(), link: Some("/chat".into()), ..PushMessage::default() };
assert!(!app.receive_push(&message));
```

It listens for as long as the component that called it is there. A `PushMessage` has `title`, `text`, `link` and `data`, with whatever else your server has sent, as texts.

Your code does not run here for a message that comes while the app is behind or closed. Load what is new when the user [comes back](files.md#in-front-or-in-the-background), or [look at the message first](#while-the-app-is-closed).

## While the app is closed

Since 0.11, on iOS and Android. A server may not know what a message says, because it is encrypted, or may not want to tell Apple and Google. Then it sends only where to look, and the app says what the user gets to see:

```rust,ignore (needs a phone and a server)
use uxide::notifications::{PushMessage, Wake};
use uxide::prelude::*;

#[uxide::wake]
fn wake() {
    Notifications::on_wake(arrived);
}

async fn arrived(message: PushMessage) -> Wake {
    match load_order(&message.data["order"]).await {
        Ok(order) => Wake::Show(
            Notification::new(order.id, order.shop, "Your order is here").link("/orders").button("thanks", "Thank you"),
        ),
        // Better what the server has said than nothing.
        Err(_) => Wake::AsSent,
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    wake();
    uxide::launch(App);
}
```

| | |
|---|---|
| `Wake::AsSent` | The system shows the message of the server. The same happens without an answer within 18 seconds |
| `Wake::Show(Notification::new(id, title, text))` | This is shown instead, also [with buttons](files.md#buttons). On Android a later one with the same `id` replaces it; on iOS those with the same `id` stand together |
| `Wake::Quiet` | Nothing. iOS shows it all the same, without a sound: only apps with a permission of Apple may hide a message |
| `Wake::Ring(…)` | [The phone rings](#calls-that-ring) |

`Notifications::badge(count)` works in here too: call it before the answer, and the number on the icon is right while the app is closed. Without a function for messages the server can send `badge` in `aps`, and the app sets the right number when it starts.

There is no screen and no component when this runs, so it works with `data_dir`, `Secrets` and your own requests, and not with signals of the app. If the app is only behind, it runs in the same process as the app on Android, and beside it on iOS.

- **iOS** starts a small program of its own inside of your app for each message with `"mutable-content": 1` in `aps`. It contains what `#[uxide::wake]` calls and no more, so do not name a component there. It may use some 24 MB of memory. Files of `data_dir` and the `Secrets` belong to both; those of an earlier version of your app are moved at its first start. A database that both write needs the file locks of SQLite, and nobody may hold one when the app goes behind: iOS ends an app that sleeps with one. For the App Store, Xcode makes a second id, `<id of the app>.wake`, and the group `group.<id of the app>` in your account.
- **Android** starts the app without a screen. Send the message without `notification`, only with `data`, or Firebase shows it itself. With `"priority": "high"` under `android` it comes at once, also when the phone sleeps.

## Calls that ring

`Wake::Ring` makes the phone ring: with a call of the system (CallKit) on iOS, and on Android with a screen over the lock screen, or a banner while somebody uses the phone.

```rust,ignore (needs a phone and a server)
use uxide::notifications::Wake;
use uxide::ringing::{Ring, RingEvent, Ringing};

Wake::Ring(
    Ring::new("7", "Ada")
        .text("Video call")
        .video()
        .own_sound() // the app has `CallSound`, and not a web view
        .link("/calls/7"), // opens when the user answers
)

// In the function with #[uxide::wake]:
Ringing::on_event(async |id, event| match event {
    RingEvent::Rings => stop_when_the_caller_gives_up(id).await,
    RingEvent::Declined => tell_the_caller(id).await,
    RingEvent::Ended => hang_up(id).await,
    RingEvent::Muted(on) => mute(on),
    RingEvent::Answered => {}
});
```

`Ringing::stop(id)` ends it: when the caller gives up, or when somebody has answered on another device. An answered call opens the `link` in your app.

- With `own_sound`, for an app that [carries the sound itself](#the-call-itself), iOS keeps the call as one of its own. It works on a locked phone: the app starts behind the lock, opens the `link`, and `CallSound::start` waits until the system has turned the sound on. Hanging up and muting on the lock screen come as `RingEvent::Ended` and `RingEvent::Muted`. At the end call `Ringing::stop(id)`, and `Ringing::mute(id, on)` after a tap on a button of yours.
- Without it, iOS brings the app to the front, on a locked phone once it is unlocked. The call of the system ends there, because it would keep the microphone and the camera from a web view.
- The phone rings for 30 seconds, or as long as `.seconds(…)` says. `Ring::new(…).ring()` rings from the app itself.

**iOS starts a closed app for a call only with a message of its own kind.** Its token comes to `Ringing::on_token`, and the message goes to the topic `<id of the app>.voip` with `apns-push-type: voip`. If your server knows about the call, it sends that one right away, after an app with `Ring::new(…).ring()` has kept who calls. If it does not, because everything is encrypted, the code in `on_wake` calls `ring()` on it, which keeps the call on the phone before the next line runs, and then asks your server for that message. It needs no permission of Apple.

In [tests](testing.md) `app.answer_call()`, `app.end_call()` and `app.mute_call(true)` do what the user would do, in the iOS simulator too, which has no screen for calls:

```rust,ignore (a part of a test)
app.tap("Somebody calls").await; // the app calls `Ring::new(…).ring()`
app.answer_call().await;
app.see("In a call with Ada").await;
```

### Calls that the user starts

On iOS the system wants to know of these too. Then the call is on the lock screen with its buttons, and when the phone itself is called meanwhile, it asks whether to end yours.

```rust
use uxide::prelude::*;
use uxide::ringing::{Ring, Ringing};

#[component]
fn Friend() -> impl IntoView {
    let call = || {
        Ring::new("7", "Ada").video().link("/calls/7").call();
        // Now `CallSound::start("Ada")`, and tell the server.
    };
    ux! {
        View {
            Button { on_click: call, "Call Ada" }
            Button { on_click: || Ringing::stop("7"), "Hang up" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Friend);
# app.click("Call Ada");
```

- `Ringing::connected("7")` when the other side answers: the system counts the time from then on.
- `Ringing::stop("7")` at the end, whoever ends it.
- Hanging up and muting on the lock screen come to `Ringing::on_event` as `RingEvent::Ended` and `RingEvent::Muted`, and `Ended` comes also when iOS does not allow the call. `Ringing::mute("7", on)` after a tap on a button of yours.
- Call it before `CallSound::start`, which waits until the system has turned the sound on. It is for apps with [`CallSound`](#the-call-itself): a web view would get no microphone.
- On Android the notification of `CallSound` shows the call, and these lines do nothing more.
- The iOS simulator has no screen for calls and would end each at once, so there the call is only in your app.

### The call itself

Uxide carries no sound and no picture: a library such as WebRTC does, in Rust or in your own native code. What it needs of the phone is `CallSound::start("Ola").await`, before it opens the microphone. The echo goes, the call goes on while the app is behind or the screen is off, and `CallSound::speaker(true)` lets the room hear it. It ends when nothing holds it any more.

For a list of places instead of one button:

```rust
use uxide::call_sound::{CallSound, Output, OutputKind};
use uxide::prelude::*;

#[component]
fn Places() -> impl IntoView {
    let name = |output: &Output| match output.kind {
        OutputKind::Ear => "Phone".to_string(),
        OutputKind::Speaker => "Speaker".to_string(),
        _ => output.name.clone(),
    };
    ux! {
        View {
            for output in CallSound::outputs() {
                Button { text: name(&output), on_click: move || CallSound::choose(&output) }
            }
        }
    }
}
# let _ = Places;
```

- `CallSound::outputs()` is where the sound can go now: the ear, the loudspeaker, headphones with a cable, each Bluetooth device, a car. `CallSound::output()` is the one in use. Both are reactive: when somebody takes the headphones out, the button in your app is right again.
- An `Output` has a `kind` and a `name`, such as "Ada's AirPods". The ear and the loudspeaker have no name, since your app has its own words for them.
- A tablet has no ear, and beside a cable iOS offers none either.

On Android, a library in Rust that calls Java gets the machine and the `Context` from `uxide::android::java()`, and `dependencies` in `uxide.toml` takes a `.jar` or `.aar` of your app beside the names of Gradle.

On Android 14 and later, Google Play gives `USE_FULL_SCREEN_INTENT` only to apps for calls and alarms: say so in the Play Console. Without it the banner is all there is.

## iOS

You need a paid membership in the Apple Developer Program.

1. Set `team` under `[ios]` in `uxide.toml`. An app that calls `register` gets the entitlement `aps-environment` by itself. For the App Store and TestFlight, Xcode puts the value in that belongs there.
2. In your account at Apple, under Identifiers, your app needs the capability Push Notifications. Xcode turns it on when it signs the app; look there if signing fails.
3. Under Keys, make a key for the Apple Push Notifications service. The `.p8` file can be downloaded once, and belongs on your server only. Note its id, too.

The iOS simulator gives a token for the sandbox. Without a server you can try a message with `xcrun simctl push booted com.example.myapp message.json`:

```json
{ "aps": { "alert": { "title": "Your order", "body": "It is here" }, "sound": "default" }, "link": "/orders/7" }
```

## Android

1. In the [Firebase console](https://console.firebase.google.com), make a project and add an Android app with the `id` from your `uxide.toml`. Each [variant](variants.md) with an `id` of its own is another app in the same project. The code that the console shows is not needed.
2. Download `google-services.json` and name it:

   ```toml
   [android]
   google_services = "google-services.json"
   ```

   It holds no secrets and may be in your repository.
3. For your server, make a key for a service account: Project settings → Service accounts. That file is a secret.

Without the file, the app builds and works, the build says what is missing, and `register` answers with an error. `adb logcat -s FirebaseMessaging Firebase-Installations` shows why Firebase gives no token. An emulator needs an image with the Google Play services.

Nothing is sent to Google before the first `register`, and there are no analytics in it. The token is the *Firebase installation ID*, which replaces the older registration tokens. If your native code uses other parts of Firebase, start them with `FirebaseApp.initializeApp(context)`.

The app gets the library Firebase Cloud Messaging and becomes about 2.3 MB larger. The library is under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0.txt): name it where your app lists the software of others, such as "Firebase Android SDK, © Google LLC, Apache License 2.0". The parts of Google Play services that come with it are under the [Android SDK License](https://developer.android.com/studio/terms.html). Google Play asks which data an app collects; this is an ID of the device.

## Web

1. Make a pair of keys (VAPID), once: `cargo run -- keys` in the [sender](#what-the-server-sends), or any tool for Web Push. A new pair makes all tokens worthless.
2. The public one goes into `uxide.toml`, the private one only to your server:

   ```toml
   [web]
   push_key = "BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U"
   ```

The page has to come over HTTPS; `localhost` works too. On an iPhone it works only after the user has added the app to the home screen.

The messages are taken by a service worker, the file `uxide-push.worker.js` in the site of an app that calls `register`. It has a scope of its own, `uxide-push/`, and does not touch requests, so your app can have another service worker.

## What the server sends

The repository has a [small sender in Rust](https://github.com/k18k/uxide/tree/main/docs/send-push) for all three, to try the way and to copy from. It needs the key that you have made for [iOS](#ios), [Android](#android) or the [web](#web), and a token:

```bash
cargo run -- token.json "Your order" "It is here" /orders/7
```

| Service | Where | What |
|---|---|---|
| `apns`, `apns-sandbox` | `https://api.push.apple.com/3/device/<token>`, or `api.sandbox.push.apple.com` | `{"aps": {"alert": {"title": "…", "body": "…"}, "sound": "default"}, "link": "/orders/7"}` |
| `fcm` | `https://fcm.googleapis.com/v1/projects/<project>/messages:send` | `{"message": {"fid": "<token>", "notification": {"title": "…", "body": "…"}, "data": {"link": "/orders/7"}}}` |
| `web` | the `endpoint` in the token, which is JSON | `{"title": "…", "body": "…", "link": "/orders/7", "data": {}}`, encrypted for this browser |

- Any library for these services works with the same content. One for Firebase that knows only `token` takes the ID there too, for now.
- Delete a token when a service says that nobody has it: 410 from Apple and from browsers, `UNREGISTERED` from Firebase. If the app is still there, `on_token` reports its token again at the next start.
- A message for Firebase without `notification`, with `title` and `body` in `data`, is shown as well.
- A user can have several devices, so tell the others when something is done.

## What is missing

- Messages that wake the app to do something without showing anything, on iOS.
- Pictures in a notification, except for what the services do by themselves. Buttons are only in those that the app shows itself, and in `Wake::Show`.

All of this has been tried in the iOS simulator, an Android emulator, Chromium and Firefox. A message that wakes the closed app, and one for a call, have come through Apple to the simulator and through Firebase to an emulator with real keys. On an iPhone 11 a message came, and calls rang and were answered, also while it was locked. Phones with Android have not been tried yet ([#156](https://github.com/k18k/uxide/issues/156)).
