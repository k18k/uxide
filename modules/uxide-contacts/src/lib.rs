#![doc = include_str!("../README.md")]

use serde::{Deserialize, Serialize};
use uxide::native_module;

/// What the user has chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picked {
    pub name: String,
    /// The phone number or the e-mail address, as it is written in the contacts.
    pub value: String,
}

/// The contacts of the phone.
#[native_module(ios = "UxideContacts", android = "uxide.contacts.Contacts")]
pub trait Contacts {
    /// Lets the user choose a phone number.
    fn pick_phone() -> Option<Picked>;
    /// Lets the user choose an e-mail address.
    fn pick_email() -> Option<Picked>;
}

#[cfg(test)]
mod tests {
    use uxide::prelude::*;

    use super::*;

    #[test]
    fn the_chosen_number_arrives() {
        let app = uxide::headless::Headless::mount(|| {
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
