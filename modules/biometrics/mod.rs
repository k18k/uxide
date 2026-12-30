//! Recognizing the user by face or fingerprint.

use uxide_macros::native_module;

#[cfg(doc)]
use crate::secrets::GuardedSecrets;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Face ID, Touch ID or a fingerprint.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Lock(open: Signal<bool>) -> impl IntoView {
///     let unlock = move || {
///         // The second text is the button for another way in, such as a PIN.
///         Biometrics::unlock("Unlock your notes", "Use the PIN").then(move |ok| open.set(ok));
///     };
///     ux! { Button { on_click: unlock, "Unlock" } }
/// }
/// # let open = signal(false);
/// # let app = uxide::headless::Headless::mount(move || ux! { Lock { open: open } });
/// # app.click("Unlock");
/// # app.reply_native("Biometrics.unlock", true);
/// # assert!(open.get());
/// ```
///
/// iOS wants `NSFaceIDUsageDescription` under `[ios.info]` in `uxide.toml`. In
/// browsers nothing is available, and `unlock` answers `false`.
///
/// `unlock` takes no code: an app that has none of its own asks with `unlock_with_code`, or
/// people who remove their fingerprints are locked out for good.
///
/// The answer only tells your code what to show. A value that must stay closed
/// without the user belongs into [`GuardedSecrets`].
#[native_module(ios = "UxideBiometrics", android = "dev.uxide.Biometrics", web = "UxideBiometrics", gtk = gtk, windows = windows, mac)]
pub trait Biometrics {
    /// Whether the device has a sensor and the user has set it up.
    fn available() -> bool;
    /// Asks the user, with the reason. Answers whether they were recognized.
    fn unlock(reason: String, other_way: String) -> bool;
    /// Whether the phone has a code, so that [`unlock_with_code`](Self::unlock_with_code) can
    /// ask for it. Stays `true` after wrong tries and without any finger.
    fn has_code() -> bool;
    /// Asks for the owner of the phone: a face or a finger, or else the code that opens the
    /// phone. For a lock that nobody can lose the key of. Answers whether it was them.
    fn unlock_with_code(reason: String) -> bool;
}
