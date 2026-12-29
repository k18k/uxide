//! Knows which screen was opened from which, to tell the one below when it is
//! on top again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::context::{provide_context, try_use_context};
use crate::platform::platform;
use crate::reactive::{Signal, on_cleanup};
use crate::router::Kind;

/// The screen of the running code, in the context of all it shows: its number
/// after those of the screens below it. The first of all is 0.
#[derive(Clone)]
struct Path(Rc<[u64]>);

/// Whether the running code is a screen of a `Stack`, and not around one.
#[derive(Clone, Copy)]
struct InStack(bool);

/// The tab that the running code is in, and the tabs around that one.
#[derive(Clone)]
struct InTab(Rc<TabPlace>);

struct TabPlace {
    /// Known once the `Tabs` have all their tabs: which is selected, and the
    /// position of this one.
    position: Cell<Option<(Signal<usize>, usize)>>,
    around: Option<InTab>,
}

impl InTab {
    fn is_selected(&self) -> bool {
        let selected = |(selected, position): (Signal<usize>, usize)| selected.get_untracked() == position;
        self.0.position.get().is_none_or(selected) && self.0.around.as_ref().is_none_or(InTab::is_selected)
    }
}

/// A screen or a sheet that was opened.
#[derive(Clone)]
struct Open {
    path: Path,
    is_sheet: bool,
    in_cover: bool,
    tab: Option<InTab>,
}

const FIRST: u64 = 0;

type Handler = Rc<dyn Fn()>;

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    /// The screens that have closed since the last [`settle`].
    static CLOSED: RefCell<Vec<Path>> = const { RefCell::new(Vec::new()) };
    /// What to run, by the number of the screen and one of its own.
    static HANDLERS: RefCell<Vec<(u64, u64, Handler)>> = const { RefCell::new(Vec::new()) };
}

fn number() -> u64 {
    NEXT.replace(NEXT.get() + 1)
}

fn is_open(screen: u64) -> bool {
    screen == FIRST || OPEN.with_borrow(|open| open.iter().any(|open| open.path.0.last() == Some(&screen)))
}

thread_local! {
    /// The number that the app itself has given to the next screen of a package.
    static NEXT_PLACE: Cell<Option<u64>> = const { Cell::new(None) };
}

/// In a package: the next screen that is built has this number.
pub fn next_is(number: u64) {
    NEXT_PLACE.set(Some(number));
}

/// In a package: builds a component that stands in this place of the app.
pub fn in_place<R>(number: u64, build: impl FnOnce() -> R) -> R {
    crate::context::Context::current().run(|| {
        provide_context(Path([number].into()));
        build()
    })
}

/// The number of the screen or the place that the running code belongs to.
pub fn place() -> Option<u64> {
    try_use_context::<Path>().and_then(|path| path.0.last().copied())
}

/// The user is back on this screen.
pub fn returned(screen: u64) {
    let handlers = HANDLERS.with_borrow(Clone::clone);
    for (_, _, run) in handlers.iter().filter(|(own, ..)| *own == screen) {
        crate::platform::guard(|| run());
    }
}

/// In a package every screen is a place that the app itself keeps in order. Returns whether
/// this is one.
pub(crate) fn is_place() -> bool {
    let is_package = crate::patches::inside::elsewhere().is_some();
    if is_package && let Some(number) = NEXT_PLACE.take() {
        provide_context(Path([number].into()));
    }
    is_package
}

/// Called where a screen or a sheet is built, before its content is.
pub(crate) fn begin_screen(kind: Kind) {
    if is_place() {
        return;
    }
    let below = match kind {
        // There is no way back from it.
        Kind::Replaced => None,
        _ => try_use_context::<Path>().or_else(|| OPEN.with_borrow(|open| open.last().map(|open| open.path.clone()))),
    };
    let mut screens = below.map_or_else(|| vec![FIRST], |path| path.0.to_vec());
    screens.push(number());
    let path = Path(screens.into());
    provide_context(path.clone());
    let is_sheet = kind == Kind::Sheet;
    provide_context(InStack(!is_sheet));
    let open = Open { path: path.clone(), is_sheet, in_cover: crate::covers::inside(), tab: try_use_context() };
    OPEN.with_borrow_mut(|all| all.push(open));
    on_cleanup(move || {
        // The app may be closing, and its lists be gone.
        let _ = OPEN.try_with(|open| open.borrow_mut().retain(|other| !Rc::ptr_eq(&other.path.0, &path.0)));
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
        let is_covered = |open: &Open| open.path.0.contains(&screen) && open.path.0.last() != Some(&screen);
        if OPEN.with_borrow(|open| open.iter().any(is_covered)) {
            continue;
        }
        told.push(screen);
        returned(screen);
    }
}

/// In a package: a stack or a tab is a place of its own, because what opens from it opens there.
fn begin_place() -> Option<u64> {
    let number = (crate::patches::inside::elsewhere()?.fresh)();
    provide_context(Path([number].into()));
    Some(number)
}

/// Called where a `Stack` begins: what follows is its first screen. Returns its number in a
/// package.
pub(crate) fn begin_stack() -> Option<u64> {
    provide_context(InStack(true));
    begin_place()
}

/// A tab whose content is being built.
pub(crate) struct NewTab(InTab, #[cfg_attr(not(target_os = "wasi"), allow(dead_code))] Option<u64>);

/// Called where a `Tab` begins, before its content is built.
pub(crate) fn begin_tab() -> NewTab {
    let tab = InTab(Rc::new(TabPlace { position: Cell::new(None), around: try_use_context() }));
    provide_context(tab.clone());
    NewTab(tab, begin_place())
}

impl NewTab {
    /// Its number in a package.
    #[cfg(target_os = "wasi")]
    pub(crate) fn number(&self) -> Option<u64> {
        self.1
    }

    /// Says where it has ended up.
    pub(crate) fn placed(&self, selected: Signal<usize>, position: usize) {
        self.0.0.position.set(Some((selected, position)));
    }
}

/// A place in the app, to ask later whether the user sees it.
pub struct Here {
    screen: u64,
    in_stack: bool,
    in_cover: bool,
    tab: Option<InTab>,
}

/// The place of the running code.
pub fn here() -> Here {
    Here {
        screen: place().unwrap_or(FIRST),
        in_stack: try_use_context::<InStack>().is_some_and(|InStack(is_in)| is_in),
        in_cover: crate::covers::inside(),
        tab: try_use_context(),
    }
}

impl Here {
    /// Whether nothing lies over it. A sheet covers everything, a pushed screen
    /// only what is in the `Stack` under it.
    pub fn is_on_top(&self) -> bool {
        if let Some(elsewhere) = crate::patches::inside::elsewhere() {
            return (elsewhere.is_on_top)(self.screen);
        }
        // Each screen between this one and the top is in the list.
        let is_over = |open: &Open| {
            let opened_from = open.path.0.split_last().map_or(&[][..], |(_, below)| below);
            opened_from.contains(&self.screen)
                // What lies under a cover is not over it.
                && open.in_cover == self.in_cover
                && (self.in_stack || open.is_sheet)
                && open.tab.as_ref().is_none_or(InTab::is_selected)
        };
        self.in_cover == crate::covers::any()
            && self.tab.as_ref().is_none_or(InTab::is_selected)
            && !OPEN.with_borrow(|open| open.iter().any(is_over))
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
    let screen = place().unwrap_or(FIRST);
    if let Some(elsewhere) = crate::patches::inside::elsewhere() {
        (elsewhere.wants_returns)(screen);
    }
    let own = number();
    let run: Handler = Rc::new(crate::context::handler("on_return", run));
    HANDLERS.with_borrow_mut(|handlers| handlers.push((screen, own, run)));
    on_cleanup(move || {
        let _ = HANDLERS.try_with(|handlers| handlers.borrow_mut().retain(|(_, number, _)| *number != own));
    });
}
