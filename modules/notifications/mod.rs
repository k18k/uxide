//! Notifications that the app shows by itself.

use uxide_macros::native_module;

/// Notifications the app shows by itself, now or later, also when it is closed.
/// (Messages that a server sends are not supported yet.)
///
/// The permission Android needs for it is added by itself.
#[native_module(ios = "UxideNotifications", android = "dev.uxide.Notifications")]
pub trait Notifications {
    /// Asks the user, unless they have answered before. Returns whether the
    /// app may show notifications.
    fn ask() -> bool;
    /// Shows a notification in `seconds`, or at once for 0. One with the same
    /// `id` is replaced. A tap opens the app at `link`, an address like
    /// `/orders/7` (see [`crate::routes`]).
    fn show(id: String, title: String, text: String, seconds: u32, link: Option<String>);
    /// Removes a notification that is shown or still to come.
    fn cancel(id: String);
}
