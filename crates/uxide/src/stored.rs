//! A handle for a value that does not change.

use crate::reactive::{Signal, signal};

/// Holds a value that does not change, behind a handle that is `Copy` like a
/// signal. Made by [`stored`].
pub struct Stored<T> {
    value: Signal<T>,
}

impl<T> Clone for Stored<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Stored<T> {}

/// Keeps a value for the handlers and blocks of a component. Each branch of an
/// `if`, `match` or `for` in `ux!` is a closure of its own, and a value that is
/// not `Copy` would have to be cloned for every one of them.
///
/// ```
/// use uxide::prelude::*;
///
/// #[derive(Clone)]
/// struct Client { name: String }
/// impl Client {
///     fn call(&self) {}
///     fn hang_up(&self) {}
/// }
///
/// #[component]
/// fn Call(client: Client, lines: Vec<String>) -> impl IntoView {
///     let (client, lines) = (stored(client), stored(lines));
///     let ringing = signal(true);
///     ux! {
///         View {
///             if ringing {
///                 Button { on_click: move || client.with(|client| client.call()), "Accept" }
///             } else {
///                 Button { on_click: move || client.with(|client| client.hang_up()), "Hang up" }
///             }
///             if lines.with(|lines| lines.is_empty()) { Text { "Nothing" } }
///             for line in lines.get() { Text { "{line}" } }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! {
/// #     Call { client: Client { name: "Ada".into() }, lines: vec!["Hello".to_string()] }
/// # });
/// # assert_eq!((app.texts(), app.click("Accept")), (vec!["Hello".to_string()], true));
/// ```
///
/// Like a signal it lives as long as the screen, or the branch, that made it.
#[track_caller]
pub fn stored<T: 'static>(value: T) -> Stored<T> {
    Stored { value: signal(value) }
}

impl<T: 'static> Stored<T> {
    /// Reads the value by reference.
    #[track_caller]
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.value.with_untracked(read)
    }

    /// A copy of the value.
    #[track_caller]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.value.get_untracked()
    }

    /// Whether the screen that made it is still shown.
    pub fn is_alive(&self) -> bool {
        self.value.is_alive()
    }
}
