//! The screen itself: keeping it on, and how the phone has to be held.

use std::cell::{Cell, RefCell};

use uxide_macros::native_module;

use crate::prop::IntoProp;
use crate::reactive::{effect, on_cleanup, untrack};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideAwake", android = "dev.uxide.Awake", web = "UxideAwake", gtk = gtk, windows = windows, mac)]
trait Awake {
    fn keep(on: bool);
}

#[native_module(ios = "UxideTurning", android = "dev.uxide.Turning", web = "UxideTurning", gtk = gtk, windows = windows, mac)]
trait Turning {
    /// `Portrait`, `Landscape`, or nothing for what `uxide.toml` says.
    fn lock(orientation: String);
}

thread_local! {
    /// How many components want the screen to stay on.
    static WANTED: Cell<usize> = const { Cell::new(0) };
    /// The locks of the open screens, the last one counts.
    static LOCKS: RefCell<Vec<(u64, Orientation)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

fn want(on: bool) {
    // The app may be closing, and its lists be gone.
    let Ok(before) = WANTED.try_with(Cell::get) else { return };
    let now = if on { before + 1 } else { before.saturating_sub(1) };
    WANTED.set(now);
    if (before == 0) != (now == 0) {
        Awake::keep(on).run();
    }
}

/// Keeps the screen from switching off, for as long as the component that calls
/// it is shown: a recipe, a map, a film.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Film() -> impl IntoView {
///     let playing = signal(false);
///     keep_screen_on(playing); // or `true`
///     ux! { Button { on_click: move || playing.update(|on| *on = !*on), "Play" } }
/// }
/// # let app = uxide::headless::Headless::mount(Film);
/// # assert!(app.native_calls().is_empty());
/// # app.click("Play");
/// # assert_eq!(app.native_calls(), [r#"Awake.keep({"on":true})"#]);
/// ```
///
/// Call it in a component. A handler has no end, so there it would stay on until
/// the app closes. A browser allows it only on pages with `https` and not when
/// the battery is low.
pub fn keep_screen_on<M>(on: impl IntoProp<bool, M>) {
    let on = on.into_prop();
    let mine = std::rc::Rc::new(Cell::new(false));
    let held = mine.clone();
    effect(move || {
        let on = on.current();
        if held.replace(on) != on {
            untrack(|| want(on));
        }
    });
    on_cleanup(move || {
        if mine.replace(false) {
            want(false);
        }
    });
}

/// How the phone has to be held; see [`lock_orientation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    /// Either side up.
    Landscape,
}

fn turn() {
    let wanted = LOCKS.try_with(|locks| locks.borrow().last().map(|(_, orientation)| *orientation));
    if let Ok(wanted) = wanted {
        Turning::lock(wanted.map_or(String::new(), |orientation| format!("{orientation:?}"))).run();
    }
}

/// Turns the app and keeps it so, for as long as the component that calls it is
/// shown: a film, a game, a scanner. Afterwards `orientation` in `uxide.toml`
/// counts again, or the lock of the screen below.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Film() -> impl IntoView {
///     lock_orientation(Orientation::Landscape);
///     ux! { Text { "The film" } }
/// }
/// # let app = uxide::headless::Headless::mount(Film);
/// # assert_eq!(app.native_calls(), [r#"Turning.lock({"orientation":"Landscape"})"#]);
/// ```
///
/// It works on phones. Tablets may ignore it, since there the app can be one of
/// several windows, and a browser turns only a page that fills the whole screen.
pub fn lock_orientation(orientation: Orientation) {
    let id = NEXT.replace(NEXT.get() + 1);
    LOCKS.with_borrow_mut(|locks| locks.push((id, orientation)));
    turn();
    on_cleanup(move || {
        let _ = LOCKS.try_with(|locks| locks.borrow_mut().retain(|(own, _)| *own != id));
        turn();
    });
}

/// Forgets what an app in another test wanted.
pub(crate) fn forget() {
    WANTED.set(0);
    LOCKS.take();
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn the_screen_stays_on_until_nobody_wants_it_any_more() {
        let (film, song) = (signal(false), signal(false));
        let app = Headless::mount(move || {
            ux! {
                View {
                    if film { { keep_screen_on(true); ux! { Text { "Film" } } } }
                    if song { { keep_screen_on(true); ux! { Text { "Song" } } } }
                }
            }
        });
        film.set(true);
        song.set(true);
        film.set(false);
        assert_eq!(app.native_calls(), [r#"Awake.keep({"on":true})"#]);
        song.set(false);
        assert_eq!(app.native_calls()[1], r#"Awake.keep({"on":false})"#);
    }

    #[test]
    fn a_closed_screen_gives_the_orientation_back_to_the_one_below() {
        let app = Headless::mount(|| {
            lock_orientation(Orientation::Portrait);
            let open = || {
                push("Film", || {
                    lock_orientation(Orientation::Landscape);
                    ux! { Text { "Film" } }
                })
            };
            ux! { Stack { title: "Home", Button { on_click: open, "Watch" } } }
        });
        app.click("Watch");
        app.back();
        let calls = app.native_calls();
        let wanted: Vec<_> = calls.iter().map(|call| call.split('"').nth(3).unwrap_or_default()).collect();
        assert_eq!(wanted, ["Portrait", "Landscape", "Portrait"]);
    }
}
