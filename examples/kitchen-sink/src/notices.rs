//! Notifications, messages from a server, and calls.

use uxide::notifications::{Pressed, PushMessage, Wake};
use uxide::prelude::*;

use crate::checks::{Absent, Card, Said};

pub const ROWS: &[&str] = &[
    "`Notification`, shown by the app itself",
    "Buttons in a notification, `Notification` and `Notifications::on_button`",
    "The number on the icon of the app, `Notifications::badge`",
    "Messages from a server, `Notifications::register`",
    "Looking at a message before it is shown, `Notifications::on_wake`",
    "Calls of the system, `Ringing`",
    "The sound of a call that the app makes itself, `CallSound`",
    "`calls`",
];

/// Also for the small program that iOS starts for a message: no component and no signal in here.
#[uxide::wake]
pub fn wake() {
    Notifications::on_wake(async |message: PushMessage| {
        Wake::Show(
            Notification::new("message", format!("{} (seen first)", message.title), message.text).link("/section/6"),
        )
    });
    Notifications::on_button(async |pressed: Pressed| {
        let text =
            if pressed.text.is_empty() { pressed.button } else { format!("{}: {}", pressed.button, pressed.text) };
        storage::set("pressed", &text);
    });
    #[cfg(any(target_os = "ios", target_os = "android"))]
    uxide::ringing::Ringing::on_event(async |_, event| storage::set("ring", &format!("{event:?}")));
}

pub fn watch() {
    Notifications::on_message(|_| true);
}

#[component]
pub fn Notices() -> impl IntoView {
    let token = signal(String::new());
    let show = move |notification: Notification| {
        spawn(async move {
            if Notifications::ask().or(|| false).await {
                notification.after(8).show();
                alert("In eight seconds", "Close the app now, or lock the phone.");
            } else {
                alert("Not allowed", "Allow notifications in the settings of the system.");
            }
        })
    };
    let register = async move || {
        token.set(match Notifications::register().or(|| Err("Not on this platform".into())).await {
            Ok(given) => format!(
                "{{\"service\":\"{}\",\"token\":\"{}\"}}",
                given.service.name(),
                given.token.replace('"', "\\\"")
            ),
            Err(reason) => reason,
        });
    };
    ux! {
        Card {
            row: ROWS[0],
            how: "It comes while the app is closed, and a tap on it opens this section.",
            Button {
                on_click: move || show(Notification::new("plain", "Kitchen sink", "Tap me").link("/section/6")),
                "In eight seconds"
            }
        }
        Card {
            row: ROWS[1],
            how: "Answer it without opening the app. What you wrote stands here when you come back to this page.",
            Button {
                on_click: move || {
                    show(
                        Notification::new("asks", "Ada", "Are you coming?")
                            .link("/section/6")
                            .reply("answer", "Answer")
                            .button("read", "Mark as read"),
                    )
                },
                "Ask me"
            }
            Text { text: storage::get("pressed").unwrap_or("nothing pressed yet".into()) }
        }
        Card {
            row: ROWS[2],
            how: "Go to the home screen: the icon has the number. Android shows it only with a notification.",
            Row {
                gap: 12,
                Button {
                    on_click: async || {
                        if Notifications::ask().or(|| false).await {
                            Notifications::badge(7)
                        }
                    },
                    "Seven"
                }
                Button { on_click: || Notifications::badge(0), "None" }
            }
        }
        Card {
            row: ROWS[3],
            how: "Needs keys of Apple or Google. Copy what appears into a file, and send a message with docs/send-push of the repository.",
            Button { on_click: async move || register().await, "Register" }
            Said { text: token }
            Button {
                disabled: move || token.get().is_empty(),
                on_click: move || copy_to_clipboard(&token.get()),
                "Copy"
            }
        }
        Card {
            row: ROWS[4],
            how: "Send such a message while the app is closed: its title ends with \"(seen first)\", which the app has added.",
            Text { color: Color::SecondaryText, "With a message from a server" }
        }
        Card {
            row: ROWS[5],
            how: "Lock the phone at once: it rings like a call of the phone. Answer it, hang up, and come back to this page.",
            Call {} else { Absent {} }
        }
        Card {
            row: ROWS[6],
            how: "The list follows headphones that you plug in. Choose the ear, and hold the phone to it.",
            Places {} else { Absent {} }
        }
        Card {
            row: ROWS[7],
            how: "On two devices in the same network: enter the same number on both, then call on one of them. Both see and hear each other.",
            Talk {} else { Absent {} }
        }
    }
}

#[component(ios, android)]
fn Call() -> impl IntoView {
    use uxide::ringing::{Ring, Ringing};
    ux! {
        Row {
            gap: 12,
            wrap: true,
            Button {
                on_click: || after(8000, || Ring::new("kitchen", "Ada").text("Kitchen sink").link("/section/6").ring()),
                "Ring in eight seconds"
            }
            Button { on_click: || Ringing::stop("kitchen"), "Stop" }
        }
        Text { text: storage::get("ring").unwrap_or("no call yet".into()) }
    }
}

#[component(ios, android)]
fn Places() -> impl IntoView {
    use uxide::call_sound::CallSound;
    let (call, said) = (signal(None::<CallSound>), signal(String::new()));
    let start = async move || match CallSound::start("Ada").await {
        Ok(sound) => call.set(Some(sound)),
        Err(reason) => said.set(reason),
    };
    ux! {
        Row {
            gap: 12,
            Button { on_click: async move || start().await, "Start" }
            Button { on_click: move || call.set(None), "End" }
        }
        if call.with(Option::is_some) {
            for place in CallSound::outputs() {
                PlaceRow {
                    name: place.name.clone(),
                    chosen: CallSound::output().as_ref() == Some(&place),
                    on_press: move || CallSound::choose(&place),
                }
            }
            Button { on_click: || play_sound(asset("film.mp4")), "Play a sound there" }
        }
        Said { text: said }
    }
}

#[component(ios, android)]
fn PlaceRow(name: String, chosen: bool, on_press: Handler) -> impl IntoView {
    ux! { Button { on_click: move || on_press.run(), text: if chosen { format!("✓ {name}") } else { name } } }
}

// Not on computers, where nobody calls.
#[allow(dead_code)]
type OnNote = std::rc::Rc<dyn Fn(crate::api::calls::Note)>;

/// Hears what the other device has to say, as long as both wait in the same room.
#[component(ios, android, web)]
fn Ears(room: Signal<u32>, me: String, on_note: OnNote) -> impl IntoView {
    let room = room.get_untracked();
    uxide::rpc::subscription(move || crate::api::calls::heard(room, me.clone()), move |note| on_note(note));
    ux! { View {} }
}

#[component(ios, android, web)]
fn Talk() -> impl IntoView {
    use uxide::calls::{Call, CallPicture, CallSignal, CallState, Media};
    use uxide::rpc::mutation;

    use uxv::Uxv;

    use crate::api::calls::{self, Note};

    let (number, room) = (signal(String::new()), signal(0_u32));
    let me = format!("{:.0}-{:.0}", timestamp(), uxide::now() * 1000.0);
    let offer = signal(None::<CallSignal>);
    let send = mutation(calls::send);
    let from = me.clone();
    // Without a server that looks for a way between two networks: in the same one they find each other.
    let call = Call::new([], move |signal| {
        let signal = signal.to_json();
        send.run(Note { room: room.get_untracked(), from: from.clone(), signal }).then(|_| ());
    });
    let heard = move |note: Note| {
        let Ok(signal) = CallSignal::from_json(&note.signal) else { return };
        if signal.is_offer() { offer.set(Some(signal)) } else { call.receive(signal) }
    };
    ux! {
        if room.get() == 0 {
            TextInput { value: number, placeholder: "A number with four digits", keyboard: Keyboard::Number }
            Button {
                on_click: move || match number.get().trim().parse() {
                    Ok(new @ 1000..=9999) => room.set(new),
                    _ => alert("Four digits", "Such as 1234, the same on both devices"),
                },
                "Wait for the other device"
            }
        } else {
            Ears { room: room, me: me.clone(), on_note: std::rc::Rc::new(heard) as OnNote }
            View { height: 300, CallPicture { call } }
            Text {
                text: move || match call.state() {
                    CallState::Idle => "Ready".to_string(),
                    CallState::Connecting => "Connecting…".into(),
                    CallState::Ended(reason) => format!("Ended: {reason:?}"),
                    other => format!("{other:?}"),
                },
            }
            Row {
                gap: 12,
                wrap: true,
                Button { on_click: move || call.start(Media::Video), "Call with a picture" }
                Button { on_click: move || call.start(Media::Voice), "Call" }
                if let Some(asked) = offer.get() {
                    Button {
                        on_click: move || {
                            call.answer(asked.clone(), if asked.is_video() { Media::Video } else { Media::Voice });
                            offer.set(None);
                        },
                        "Answer"
                    }
                }
                Button { on_click: move || call.hang_up(), "Hang up" }
            }
        }
    }
}
