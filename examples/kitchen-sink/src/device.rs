//! What only a device in the hand can answer.

use uxide::location::{Accuracy, Location};
use uxide::permissions::Access;
use uxide::prelude::*;

use crate::checks::{Absent, Card, Said};

pub const ROWS: &[&str] = &[
    "`Permission`",
    "`location`",
    "`contacts`",
    "`Biometrics`",
    "`unlock_with_code`, `has_code`",
    "`haptic`",
    "`keep_screen_on`",
    "`lock_orientation`",
    "`copy_to_clipboard`, `open_url`",
    "`ask_for_review`",
    "`open_app_settings`",
];

#[component]
pub fn Phone() -> impl IntoView {
    let (place, unlocked, code) = (signal(String::new()), signal(String::new()), signal(String::new()));
    let (awake, pasted, reviewed) = (signal(false), signal(String::new()), signal(String::new()));
    keep_screen_on(awake);
    let locate = async move || {
        place.set("Looking…".into());
        place.set(match Location::current(Accuracy::Block).await {
            Ok(place) => format!("{:.3}, {:.3}", place.latitude, place.longitude),
            Err(reason) => reason,
        });
    };
    ux! {
        Card {
            row: ROWS[0],
            how: "The word changes with your answer. After a no, allow it in the settings and come back: it changes again.",
            Permissions {}
        }
        Card {
            row: ROWS[1],
            how: "About right, after a question of the system. The report does not say where.",
            Button { on_click: async move || locate().await, "Where am I?" }
            Said { text: place }
        }
        Card {
            row: ROWS[2],
            how: "The list of the system opens, and the app sees only whom you choose.",
            Friend {} else { Absent {} }
        }
        Card {
            row: ROWS[3],
            how: "Your face or your finger opens it, a wrong one does not.",
            Button {
                on_click: async move || {
                    let text = if !Biometrics::available().await {
                        "Nothing is set up on this device"
                    } else if Biometrics::unlock("Open the kitchen sink", "Use a password").await {
                        "Open"
                    } else {
                        "Closed"
                    };
                    unlocked.set(text.into());
                },
                "Unlock"
            }
            Said { text: unlocked }
        }
        Card {
            row: ROWS[4],
            how: "Fail with the face or the finger: the code of the phone opens it, too.",
            Button {
                on_click: async move || {
                    let text = if !Biometrics::has_code().await {
                        "This device has no code"
                    } else if Biometrics::unlock_with_code("Open the kitchen sink").await {
                        "Open"
                    } else {
                        "Closed"
                    };
                    code.set(text.into());
                },
                "Unlock with the code"
            }
            Said { text: code }
        }
        Card { row: ROWS[5], how: "You feel a short tap.", Button { on_click: haptic, "Tap me" } }
        Card {
            row: ROWS[6],
            how: "Turn it on and wait longer than the screen usually stays on.",
            Row {
                align: Align::Center,
                Text { grow: 1, "Keep the screen on" }
                Switch { value: awake, label: "Keep the screen on" }
            }
        }
        Card {
            row: ROWS[7],
            how: "The next screen stays wide, however you hold the phone. This one turns again. In a browser only a page that fills the screen can do it.",
            Button { on_click: || push("Wide", Wide), "Open it" }
        }
        Card {
            row: ROWS[8],
            how: "Copy, then paste into the field. The other button opens the browser.",
            Row {
                gap: 12,
                Button { on_click: || copy_to_clipboard("From the kitchen sink 🍴"), "Copy" }
                Button { on_click: || open_url("https://uxide.dev/"), "Open uxide.dev" }
            }
            TextInput { value: pasted, placeholder: "Paste here" }
        }
        Card {
            row: ROWS[10],
            how: "The page of this app in the settings opens, on a Mac that of all apps. Elsewhere the app says that there is none.",
            Button {
                on_click: || {
                    open_app_settings().or(|| alert("No such page", "This platform has no settings for one app.")).run()
                },
                "Settings of this app"
            }
        }
        Card {
            row: ROWS[9],
            how: "The system may show five stars, and decides by itself whether it does.",
            Button {
                on_click: move || {
                    reviewed.set(if ask_for_review() { "The system was asked" } else { "Not on this platform" }.into())
                },
                "Ask"
            }
            Said { text: reviewed }
        }
    }
}

#[component]
fn Permissions() -> impl IntoView {
    const ALL: [(&str, Permission); 4] = [
        ("Camera", Permission::Camera),
        ("Microphone", Permission::Microphone),
        ("Location", Permission::Location),
        ("Notifications", Permission::Notifications),
    ];
    let word = |access: Access| match access {
        Access::Unknown => "unknown",
        Access::NotAsked => "not asked",
        Access::Granted => "allowed",
        Access::Denied => "refused",
        Access::Restricted => "not possible",
    };
    ux! {
        for (name, permission) in ALL {
            Row {
                gap: 12,
                align: Align::Center,
                Text { grow: 1, "{name}" }
                Text { color: Color::SecondaryText, text: move || word(permission.access()) }
                Button { on_click: move || permission.ask(|_| {}), label: format!("Ask for: {name}"), "Ask" }
            }
        }
    }
}

#[component(ios, android, mac)]
fn Friend() -> impl IntoView {
    use uxide::contacts::Contacts;
    let said = signal(String::new());
    ux! {
        Row {
            gap: 12,
            Button {
                on_click: async move || {
                    said.set(
                        Contacts::pick_phone()
                            .await
                            .map_or("closed".into(), |one| format!("{}: {}", one.name, one.value)),
                    )
                },
                "A number"
            }
            Button {
                on_click: async move || {
                    said.set(
                        Contacts::pick_email()
                            .await
                            .map_or("closed".into(), |one| format!("{}: {}", one.name, one.value)),
                    )
                },
                "An e-mail"
            }
        }
        Said { text: said }
    }
}

#[component]
fn Wide() -> impl IntoView {
    lock_orientation(Orientation::Landscape);
    ux! {
        View {
            padding: 24,
            gap: 12,
            Text { "Turn the phone: this screen stays wide." }
            Button { on_click: pop, "Back" }
        }
    }
}
