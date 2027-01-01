//! Lets the user choose somebody from the contacts of the phone.
//!
//! ```
//! use uxide::contacts::Contacts;
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Invite() -> impl IntoView {
//!     let number = signal(String::new());
//!     ux! {
//!         View {
//!             TextInput { value: number, placeholder: "Phone number" }
//!             Button {
//!                 // Browsers have no contacts, so say what happens there.
//!                 on_click: move || Contacts::pick_phone().or(|| None).then(move |picked| {
//!                     if let Some(picked) = picked {
//!                         number.set(picked.value);
//!                     }
//!                 }),
//!                 "Choose from contacts"
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! No permission is needed: the app sees only what the user has chosen.

use uxide_macros::native_module;

/// What the user has chosen.
#[derive(Debug, Clone, PartialEq, Eq, uxv::Uxv)]
pub struct Picked {
    pub name: String,
    /// The phone number or the e-mail address, as it is written in the contacts.
    pub value: String,
}

/// The contacts of the phone. Browsers have none, so an app for the web too
/// needs a fallback.
#[native_module(ios = "UxideContacts", android = "dev.uxide.Contacts", mac)]
pub trait Contacts {
    /// Lets the user choose a phone number.
    fn pick_phone() -> Option<Picked>;
    /// Lets the user choose an e-mail address.
    fn pick_email() -> Option<Picked>;
}

#[cfg(all(test, not(any(uxide_gtk, uxide_windows))))]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn the_chosen_number_arrives() {
        let app = Headless::mount(|| {
            let name = signal(String::new());
            let pick = move || {
                Contacts::pick_phone()
                    .then(move |picked| name.set(picked.map_or("nobody".into(), |picked| picked.name)));
            };
            ux! { View { Button { on_click: pick, "Pick" } Text { text: name } } }
        });
        app.click("Pick");
        app.reply_native("Contacts.pickPhone", Picked { name: "Ada".into(), value: "+48 600 000 000".into() });
        assert_eq!(app.texts(), ["Ada"]);
        app.click("Pick");
        app.reply_native("Contacts.pickPhone", None::<Picked>);
        assert_eq!(app.texts(), ["nobody"]);
    }
}
