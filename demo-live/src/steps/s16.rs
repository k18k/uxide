//! Step 16: nothing is shown before the owner has unlocked it.

use uxide::biometrics::Biometrics;
use uxide::prelude::*;

use super::s11::Todos;

#[component]
fn Locked(open: Signal<bool>) -> impl IntoView {
    ux! {
        Button {
            on_click: move || {
                Biometrics::unlock(
                    "Unlock your todos",
                    "Use the PIN",
                )
                .then(move |ok| open.set(ok))
            },
            "Unlock"
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let open = signal(false);
    ux! {
        Stack {
            title: "Todos",
            if open.get() {
                Todos {}
            } else {
                Locked { open }
            }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
