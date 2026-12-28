//! Programs on Linux may do what their user may. What a Flatpak may do stands in its manifest, and
//! nobody is asked while it runs.

use crate::module::Reply;

pub(super) fn access(_ask: bool, name: String, _permissions: Vec<String>, reply: Reply<String>) {
    // There is no address book that belongs to the system.
    reply(if name == "contacts" { "restricted" } else { "granted" }.to_string());
}
