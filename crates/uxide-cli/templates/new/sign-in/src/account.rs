use uxide::prelude::*;

use crate::session::Session;

#[component]
pub fn Account() -> impl IntoView {
    let session = use_context::<Session>();
    ux! {
        View {
            padding: 24,
            Button {
                on_click: move || Dialog::new("Sign out?").action("Sign out").ask(move || session.sign_out()),
                "Sign out"
            }
        }
    }
}
