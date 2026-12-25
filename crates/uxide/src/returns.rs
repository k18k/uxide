//! Knows which screen was opened from which, to tell the one below when it is
//! on top again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::context::{provide_context, try_use_context};
use crate::platform::platform;
use crate::reactive::on_cleanup;
use crate::router::Kind;

/// The screen of the running code, in the context of all it shows: its number
/// after those of the screens below it. The first of all is 0.
#[derive(Clone)]
struct Path(Rc<[u64]>);

const FIRST: u64 = 0;

type Handler = Rc<dyn Fn()>;

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static OPEN: RefCell<Vec<Path>> = const { RefCell::new(Vec::new()) };
    /// The screens that have closed since the last [`settle`].
    static CLOSED: RefCell<Vec<Path>> = const { RefCell::new(Vec::new()) };
    /// What to run, by the number of the screen and one of its own.
    static HANDLERS: RefCell<Vec<(u64, u64, Handler)>> = const { RefCell::new(Vec::new()) };
}

fn number() -> u64 {
    NEXT.replace(NEXT.get() + 1)
}

fn is_open(screen: u64) -> bool {
    screen == FIRST || OPEN.with_borrow(|open| open.iter().any(|path| path.0.last() == Some(&screen)))
}

/// Called where a screen or a sheet is built, before its content is.
pub(crate) fn begin_screen(kind: Kind) {
    let below = match kind {
        // There is no way back from it.
        Kind::Replaced => None,
        _ => try_use_context::<Path>().or_else(|| OPEN.with_borrow(|open| open.last().cloned())),
    };
    let mut screens = below.map_or_else(|| vec![FIRST], |path| path.0.to_vec());
    screens.push(number());
    let path = Path(screens.into());
    provide_context(path.clone());
    OPEN.with_borrow_mut(|open| open.push(path.clone()));
    on_cleanup(move || {
        // The app may be closing, and its lists be gone.
        let _ = OPEN.try_with(|open| open.borrow_mut().retain(|other| !Rc::ptr_eq(&other.0, &path.0)));
        let _ = CLOSED.try_with(|closed| closed.borrow_mut().push(path.clone()));
        // Not now: others may be closing with it.
        platform().timeout(0, Box::new(settle));
    });
}

/// Tells the screens that are on top again.
pub(crate) fn settle() {
    let closed = CLOSED.take();
    let mut told = Vec::new();
    for path in closed {
        let below = path.0.iter().rev().skip(1).copied().find(|screen| is_open(*screen));
        let Some(screen) = below.filter(|screen| !told.contains(screen)) else {
            continue;
        };
        let is_covered = |path: &Path| path.0.contains(&screen) && path.0.last() != Some(&screen);
        if OPEN.with_borrow(|open| open.iter().any(is_covered)) {
            continue;
        }
        told.push(screen);
        let handlers = HANDLERS.with_borrow(Clone::clone);
        for (_, _, run) in handlers.iter().filter(|(own, ..)| *own == screen) {
            crate::platform::guard(|| run());
        }
    }
}

/// Runs each time the user comes back to the screen that this component is on:
/// when a screen or a sheet that was opened from it has closed. The place to
/// load again what may have changed there.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Notes() -> impl IntoView {
///     let notes = query::<Vec<String>>("notes", || Request::get("https://example.com/notes"));
///     on_return(move || notes.refetch());
///     ux! {
///         View {
///             Button { on_click: || push("New", || ux! { Button { on_click: || pop(), "Save" } }), "Add" }
///             if let Load::Ready(notes) = notes.get() {
///                 for note in notes.clone() { Text { "{note}" } }
///             }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Notes);
/// # app.respond("https://example.com/notes", Ok((200, r#"["Milk"]"#)));
/// # app.click("Add");
/// # assert!(app.pending_requests().is_empty());
/// # app.click("Save");
/// # assert_eq!(app.pending_requests(), ["https://example.com/notes"]);
/// ```
///
/// It does not run when the screen appears for the first time. For another tab
/// watch the signal in `selected` of `Tabs`, and for coming back to the app
/// [`app_active`](crate::app_active).
#[track_caller]
pub fn on_return(run: impl Fn() + 'static) {
    let screen = try_use_context::<Path>().and_then(|path| path.0.last().copied()).unwrap_or(FIRST);
    let own = number();
    let run: Handler = Rc::new(crate::context::handler("on_return", run));
    HANDLERS.with_borrow_mut(|handlers| handlers.push((screen, own, run)));
    on_cleanup(move || {
        let _ = HANDLERS.try_with(|handlers| handlers.borrow_mut().retain(|(_, number, _)| *number != own));
    });
}
