//! A safe place for keys and passwords.

use uxide_macros::native_module;

#[cfg(doc)]
use crate::biometrics::Biometrics;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// A small safe for secrets, such as the key a server gave the user: the
/// Keychain on iOS, an encrypted file with its key in the Keystore on Android.
///
/// In a browser they are encrypted with a key that cannot be read out. Files
/// taken from the computer are useless then, but a foreign script in the page
/// could still ask for them. A cookie the page cannot read (`HttpOnly`) is
/// safer, if you have a server of your own.
///
/// ```
/// use uxide::prelude::*;
///
/// fn sign_in_again(token: Signal<Option<String>>) {
///     Secrets::get("token").then(move |saved| token.set(saved));
/// }
/// ```
#[native_module(ios = "UxideSecrets", android = "dev.uxide.Secrets", web = "UxideSecrets", gtk = gtk, windows = windows, mac)]
pub trait Secrets {
    fn get(key: String) -> Option<String>;
    fn set(key: String, value: String);
    fn remove(key: String);
}

/// Secrets that the system gives out only after it has recognized the user by
/// face or fingerprint, unlike [`Secrets`], which the app can read at any time.
///
/// ```
/// # #[uxide::main(ios, android)]
/// # fn start() {}
/// use uxide::prelude::*;
///
/// fn open_notes(key: Signal<Option<String>>) {
///     GuardedSecrets::get("notes", "Unlock your notes", "Cancel").then(move |found| key.set(found));
/// }
/// # let app = uxide::headless::Headless::mount(|| { open_notes(signal(None)); "" });
/// # assert_eq!(app.native_calls().len(), 1);
/// ```
///
/// The values are gone when the user adds or removes a face or a finger, and
/// when they turn the lock of the phone off. So keep another way to the data,
/// such as signing in again. Browsers cannot do this, so an app for the web too
/// adds `.or(…)`.
#[native_module(ios = "UxideGuardedSecrets", android = "dev.uxide.GuardedSecrets", mac)]
pub trait GuardedSecrets {
    /// Whether there is a value, without asking the user.
    fn has(key: String) -> bool;
    /// Asks the user, then answers with the value; `None` if they were not
    /// recognized, gave up, or there is none.
    fn get(key: String, reason: String, cancel: String) -> Option<String>;
    /// Stores a value, without asking. Fails without a sensor that is set up.
    fn set(key: String, value: String) -> Result<(), String>;
    fn remove(key: String);
}
