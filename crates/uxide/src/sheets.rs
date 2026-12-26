//! Sheets, and handles to them: which are open, and who closed one.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use crate::context::Context;
use crate::platform::{BuildScreen, guard, platform, screen};
use crate::reactive::{Signal, on_cleanup, permanent_signal};
use crate::router::Kind;
use crate::view::IntoView;

/// Who closed a sheet; see [`Sheet::on_dismiss`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dismissed {
    /// It was swiped down, or something beside it was touched.
    ByUser,
    /// Code called [`dismiss`] or [`Sheet::dismiss`].
    ByApp,
}

/// An open sheet: a handle to close it, or to hear when the user does. Where
/// that does not matter, [`sheet`](crate::sheet) is shorter.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     let hung_up = signal(false);
///     let ring = move || {
///         let call = Sheet::open(|| ux! { Text { "Ada is calling" } });
///         call.on_dismiss(move |by| hung_up.set(by == Dismissed::ByUser));
///         // The caller gives up after a while.
///         after(30_000, move || call.dismiss());
///     };
///     ux! {
///         View {
///             Button { on_click: ring, "Ring" }
///             if hung_up { Text { "You hung up" } }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(App);
/// # app.click("Ring");
/// # assert!(app.swipe_away_sheet());
/// # assert_eq!(app.texts(), ["You hung up"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sheet {
    id: u64,
}

type OnDismiss = Rc<dyn Fn(Dismissed)>;

struct Open {
    id: u64,
    /// Whether only the app may close it.
    held: bool,
    on_dismiss: Vec<OnDismiss>,
}

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// The open sheets, topmost last.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    /// Changes with every sheet that opens or closes.
    static CHANGES: OnceCell<Signal<u64>> = const { OnceCell::new() };
}

fn changes() -> Signal<u64> {
    CHANGES.with(|cell| *cell.get_or_init(|| permanent_signal(0)))
}

/// Takes a sheet from the list, and says who closed it to those who asked.
fn close(id: u64, by: Dismissed) -> bool {
    let closed = OPEN.with_borrow_mut(|open| {
        let position = open.iter().position(|sheet| sheet.id == id)?;
        Some(open.remove(position))
    });
    let Some(closed) = closed else {
        return false;
    };
    changes().update(|count| *count += 1);
    for run in closed.on_dismiss {
        guard(|| run(by));
    }
    true
}

fn show(build: BuildScreen) -> Sheet {
    let id = NEXT.replace(NEXT.get() + 1);
    OPEN.with_borrow_mut(|open| open.push(Open { id, held: false, on_dismiss: Vec::new() }));
    let content: BuildScreen = Box::new(move || {
        // However its content goes away, such as with a hot reload.
        on_cleanup(move || {
            if OPEN.try_with(|open| open.borrow().iter().any(|sheet| sheet.id == id)).unwrap_or(false) {
                close(id, Dismissed::ByApp);
            }
        });
        build()
    });
    platform().sheet(id, crate::covers::inside(), content);
    changes().update(|count| *count += 1);
    Sheet { id }
}

/// Closes the topmost sheet. To close a certain one, use
/// [`Sheet::dismiss`].
pub fn dismiss() {
    if let Some(id) = OPEN.with_borrow(|open| open.last().map(|sheet| sheet.id)) {
        Sheet { id }.dismiss();
    }
}

/// For backends: the user wants to close a sheet. Returns whether it closes.
pub fn close_by_user(id: u64) -> bool {
    let may_close = OPEN.with_borrow(|open| open.iter().any(|sheet| sheet.id == id && !sheet.held));
    if may_close && close(id, Dismissed::ByUser) {
        platform().dismiss_sheet(id);
    }
    may_close
}

/// Closes the topmost sheet for the user, who went back.
pub(crate) fn leave() {
    if let Some(id) = OPEN.with_borrow(|open| open.last().map(|sheet| sheet.id)) {
        close_by_user(id);
    }
}

impl Sheet {
    /// Shows content in a sheet, like [`sheet`](crate::sheet).
    pub fn open<V: IntoView>(build: impl FnOnce() -> V + 'static) -> Sheet {
        show(screen(Kind::Sheet, String::new(), Context::current(), build))
    }

    /// Closes this sheet, wherever it is among others. Does nothing if it is
    /// closed already.
    pub fn dismiss(self) {
        if close(self.id, Dismissed::ByApp) {
            platform().dismiss_sheet(self.id);
        }
    }

    /// Whether it is still open. Reactive.
    pub fn is_open(self) -> bool {
        changes().get();
        OPEN.with_borrow(|open| open.iter().any(|sheet| sheet.id == self.id))
    }

    /// Runs once, when the sheet closes, with who closed it.
    pub fn on_dismiss(self, run: impl Fn(Dismissed) + 'static) -> Self {
        let context = Context::current();
        let run: OnDismiss = Rc::new(move |by| context.run(|| run(by)));
        self.change(|sheet| sheet.on_dismiss.push(run));
        self
    }

    /// Whether only the app may close it: for a question that needs an answer.
    /// The user cannot swipe it away then, so it needs a button that does.
    pub fn modal(self, held: bool) -> Self {
        self.change(|sheet| sheet.held = held);
        platform().hold_sheet(self.id, held);
        self
    }

    fn change(self, change: impl FnOnce(&mut Open)) {
        OPEN.with_borrow_mut(|open| {
            if let Some(sheet) = open.iter_mut().find(|sheet| sheet.id == self.id) {
                change(sheet);
            }
        });
    }
}
