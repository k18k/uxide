# Location, contacts and calls

This page shows how to find out where the user is, let them choose somebody from their contacts, and connect two people in a call. Since 0.2.

Fewer apps need these three modules. They are in `uxide`, not in its prelude, and their native code and permissions go into an app only if it calls them.

## Where the user is

```rust
use uxide::location::{Accuracy, Location};
use uxide::prelude::*;

#[component]
fn Here() -> impl IntoView {
    let text = signal(String::new());
    ux! {
        View {
            Button {
                on_click: async move || match Location::current(Accuracy::Block).await {
                    Ok(place) => text.set(format!("{:.3}, {:.3}", place.latitude, place.longitude)),
                    Err(error) => text.set(error),
                },
                "Where am I?"
            }
            Text { text: text }
        }
    }
}
```

- `Location::current(accuracy)` answers once. It asks for the permission by itself; without it, or without a signal, it fails with a reason. `uxide::location::current()` is the same with `Accuracy::Block`.
- `Location::follow(accuracy).each(|place| …)` runs for every new place while the screen is shown.
- `Accuracy` is `City` (a few kilometers), `Block` (about a hundred meters) or `Exact`. The more exact, the longer it takes and the more of the battery it needs.
- `place.distance_to(&other)` is in meters.

iOS shows the user why the app asks, and without this text the call fails:

```toml
[ios.info]
NSLocationWhenInUseUsageDescription = "Sorts the shops by distance."
```

An app that never asks for `Accuracy::Exact` still lists the exact location in its Android manifest. Nothing arrives while the app is in the background.

## Somebody from the contacts

```rust
use uxide::contacts::Contacts;
use uxide::prelude::*;

#[component]
fn Invite() -> impl IntoView {
    let number = signal(String::new());
    ux! {
        View {
            TextInput { value: number, placeholder: "Phone number" }
            Button {
                on_click: move || Contacts::pick_phone().or(|| None).then(move |picked| {
                    if let Some(picked) = picked {
                        number.set(picked.value);
                    }
                }),
                "Choose from contacts"
            }
        }
    }
}
```

`Contacts::pick_phone()` and `Contacts::pick_email()` open the system's list. The answer has the `name` and the `value`, or is `None` if the user closed the list. No permission is needed: the app sees only what the user has chosen, so the stores do not ask why it reads the contacts. It cannot read all of them.

Browsers have no contacts. In an app for the web too the compiler asks for a [fallback](modules.md#platforms-without-the-module), like the `.or(|| None)` in the example.

## Voice and video calls

Between two people, over WebRTC, on all three platforms:

```rust
# #[uxide::main(ios, android, web)]
# fn start() {}
use uxide::calls::{Call, CallPicture, IceServer, Media};
use uxide::prelude::*;

#[component]
fn Talk(to: String) -> impl IntoView {
    let chat = socket_text("wss://chat.example.com", |_| {});
    let call = Call::new([IceServer::new("stun:stun.example.com")], move |signal| {
        chat.send(&(to.clone(), signal)); // your own way to the other side
    });
    ux! {
        View {
            grow: 1,
            CallPicture { call }
            Text { text: move || format!("{:?}", call.state()) }
            Button { on_click: move || call.start(Media::Video), "Call" }
            Button { on_click: move || call.hang_up(), "Hang up" }
        }
    }
}
```

When a signal of the other side arrives:

```rust
use uxide::calls::{Call, CallSignal, Media};

fn arrived(call: Call, signal: CallSignal) {
    if signal.is_offer() {
        // It rings. Ask the user, then:
        call.answer(signal, Media::Video); // or call.refuse()
    } else {
        call.receive(signal);
    }
}
```

The app carries the signals; the pictures and voices go straight from one device to the other. Signals must arrive in the order they were sent.

- **Servers.** Without any, a call works inside one network. Between two networks a STUN server is needed, and often a TURN server, which you run or rent: `IceServer::with_login(…)`.
- **`CallPicture`** must be on the screen while somebody talks, since the call runs in it. Give the container around it the size you want.
- **Devices.** Without a camera or a microphone, or without the permission, the call goes on with what there is. `CallState::Connected` says what that is.
- `call.microphone(false)` and `call.camera(false)` switch them off for a while.

```toml
[ios.info]
NSCameraUsageDescription = "Shows you to your friends in a call."
NSMicrophoneUsageDescription = "Lets your friends hear you."
```

## What calls do not do

To let the phone ring for one while the app is closed, see [calls that ring](push.md#calls-that-ring). They do not show up in the phone's own list of calls, do not connect more than two people, and do not go on in the background.
