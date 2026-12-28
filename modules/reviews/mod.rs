//! Asking for a review in the store.

use uxide_macros::native_module;

#[native_module(ios = "UxideReviews", mac)]
trait Reviews {
    fn ask();
}

/// Asks the user to rate the app, with the system's own window. Returns whether
/// this platform has one: only iOS does. Elsewhere offer a button that opens the
/// page of the app with [`open_store`](crate::open_store).
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Finished(orders: u32) -> impl IntoView {
///     if orders == 3 {
///         ask_for_review();
///     }
///     ux! { Text { "Thank you for your order" } }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Finished { orders: 3u32 } });
/// # assert_eq!(app.native_calls(), ["Reviews.ask({})"]);
/// ```
///
/// The system decides whether the window appears, at most three times a year, and
/// says nothing about it. So call it after something went well, never from a
/// button. While developing it appears every time, and in TestFlight never.
pub fn ask_for_review() -> bool {
    let has_window = !matches!(crate::release::platform_name(), "android" | "web" | "gtk");
    if has_window {
        Reviews::ask().or(|| ()).run();
    }
    has_window
}
