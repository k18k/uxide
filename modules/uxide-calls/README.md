# uxide-calls

Voice and video calls between two people, for [Uxide](https://github.com/k18k/uxide) apps on iOS, Android and the web.

```rust
use uxide::prelude::*;
use uxide_calls::{Call, CallPicture, IceServer, Media};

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

```rust,ignore
if signal.is_offer() {
    // It rings. Ask the user, then:
    call.answer(signal, Media::Video); // or call.refuse()
} else {
    call.receive(signal);
}
```

The app carries the signals; the pictures and voices go straight from one device to the other. Signals must arrive in the order they were sent.

- **Servers.** Without any, a call works inside one network. Between two networks a STUN server is needed, and often a TURN server, which you run or rent: `IceServer::with_login(…)`.
- **`CallPicture`** must be on the screen while somebody talks, since the call runs in it. Give the container around it the size you want.
- **Devices.** Without a camera or a microphone, or without the permission, the call goes on with what there is. `CallState::Connected` says what that is.
- `call.microphone(false)` and `call.camera(false)` switch them off for a while.

The system tells the user why the app asks. Write it in `uxide.toml`:

```toml
[ios.info]
NSCameraUsageDescription = "Shows you to your friends in a call."
NSMicrophoneUsageDescription = "Lets your friends hear you."
```

What it does not do: ring while the app is closed (that needs push notifications), show calls in the phone's own list, connect more than two people, or go on in the background.
