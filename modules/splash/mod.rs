//! Keeping the splash screen until there is something to show.

use std::cell::Cell;
use std::rc::Rc;

use uxide_macros::native_module;

use crate::reactive::{effect, on_cleanup};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideSplash", android = "dev.uxide.Splash", web = "UxideSplash", gtk = gtk, windows = windows, mac)]
trait Splash {
    /// From now on the splash screen stays. Too late once it has gone.
    fn keep();
    fn hide();
}

thread_local! {
    /// How many wait for something.
    static WAITING: Cell<usize> = const { Cell::new(0) };
}

/// Keeps the splash screen as long as `busy` says so, instead of taking it away
/// with the first screen. Call it while the first screen is built, and give it
/// something that follows signals:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     let ready = signal(false);
///     // With a query: `move || matches!(orders.get(), Load::Loading)`.
///     keep_splash_while(move || !ready.get());
///     after(300, move || ready.set(true));
///     ux! { Text { "Welcome back" } }
/// }
/// # let app = uxide::headless::Headless::mount(App);
/// # assert_eq!(app.native_calls(), ["Splash.keep({})"]);
/// # app.advance(300);
/// # assert_eq!(app.native_calls().last().unwrap(), "Splash.hide({})");
/// ```
///
/// It goes away for good when `busy` says no for the first time, or when the
/// component that called this is gone. Several calls wait for each other. Think
/// of a phone without a connection: waiting for a server must end at some point.
pub fn keep_splash_while(busy: impl Fn() -> bool + 'static) {
    let waits = Rc::new(Cell::new(None));
    let release = {
        let waits = waits.clone();
        move || {
            if waits.replace(Some(false)) == Some(true) {
                WAITING.set(WAITING.get() - 1);
                if WAITING.get() == 0 {
                    Splash::hide().run();
                }
            }
        }
    };
    effect({
        let release = release.clone();
        move || match (waits.get(), busy()) {
            (None, true) => {
                waits.set(Some(true));
                WAITING.set(WAITING.get() + 1);
                if WAITING.get() == 1 {
                    Splash::keep().run();
                }
            }
            (_, false) => release(),
            _ => {}
        }
    });
    on_cleanup(release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn the_splash_screen_waits_for_everyone_and_goes_away_once() {
        let (first, second) = (signal(true), signal(true));
        let app = Headless::mount(move || {
            keep_splash_while(move || first.get());
            keep_splash_while(move || second.get());
            "Hello"
        });
        assert_eq!(app.native_calls(), ["Splash.keep({})"]);
        first.set(false);
        assert_eq!(app.native_calls().len(), 1);
        second.set(false);
        assert_eq!(app.native_calls(), ["Splash.keep({})", "Splash.hide({})"]);
        first.set(true);
        first.set(false);
        assert_eq!(app.native_calls().len(), 2);
    }

    #[test]
    fn nothing_is_kept_when_everything_is_there() {
        let app = Headless::mount(|| {
            keep_splash_while(|| false);
            "Hello"
        });
        assert!(app.native_calls().is_empty());
    }
}
