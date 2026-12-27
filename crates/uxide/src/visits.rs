//! Which screens the user sees, one after another: for analytics.
//!
//! Nothing here is in an app that does not call [`on_screen`]: the router and
//! the elements know this code only through the pointers that it sets.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::context::handler_with;
use crate::platform::{guard, platform};
use crate::reactive::{effect, on_cleanup, signal, untrack};
use crate::router::{self, Top};
use crate::view::{Node, Tabs};

/// A screen that the user sees now; see [`on_screen`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Visit {
    address: String,
    route: &'static str,
    title: String,
    is_sheet: bool,
    is_return: bool,
}

impl Visit {
    /// With what follows a `?`, for the package of a patchable app.
    #[doc(hidden)]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The address without what follows a `?`, like `/orders/7`. Empty for a
    /// screen without an address.
    pub fn path(&self) -> &str {
        self.address.split('?').next().unwrap_or_default()
    }

    /// The address as the enum of the routes describes it, like `/orders/{id}`:
    /// one name for all orders, with nothing in it about the user. Empty for a
    /// screen without an address.
    pub fn route(&self) -> &str {
        self.route
    }

    /// What the title bar or the tab said when the screen opened. Often empty for a
    /// sheet.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The [`route`](Self::route), or the title where there is none.
    pub fn name(&self) -> &str {
        if self.route.is_empty() { &self.title } else { self.route }
    }

    pub fn is_sheet(&self) -> bool {
        self.is_sheet
    }

    /// Whether the user has come back to it from a screen that closed.
    pub fn is_return(&self) -> bool {
        self.is_return
    }
}

type Handler = Rc<dyn Fn(Visit)>;

#[derive(Default)]
struct Visits {
    handlers: Vec<(u64, Handler)>,
    last: Option<Top>,
    /// What was seen before: the screens under others, and the tabs.
    seen: Vec<(u64, String)>,
}

thread_local! {
    static VISITS: RefCell<Visits> = RefCell::new(Visits::default());
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static IS_WAITING: Cell<bool> = const { Cell::new(false) };
    /// What the router and `Tabs` call, once somebody listens.
    static HOOKS: Cell<Option<Hooks>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Hooks {
    moved: fn(),
    settle: fn(),
    tabs: fn(&mut Tabs),
}

/// The user may be somewhere else.
pub(crate) fn moved() {
    if let Ok(Some(hooks)) = HOOKS.try_with(Cell::get) {
        (hooks.moved)();
    }
}

/// Does now what waits for the end of a move. For tests.
pub(crate) fn settle() {
    if let Some(hooks) = HOOKS.get() {
        (hooks.settle)();
    }
}

/// Tabs are being built.
pub(crate) fn tabs(tabs: &mut Tabs) {
    if let Some(hooks) = HOOKS.get() {
        (hooks.tabs)(tabs);
    }
}

/// Forgets the app of another test.
pub(crate) fn forget() {
    HOOKS.set(None);
    IS_WAITING.set(false);
    VISITS.take();
}

/// A move can have several steps, such as closing a sheet and opening a screen.
/// Only where it ends counts.
fn wait() {
    if !IS_WAITING.replace(true) {
        platform().timeout(0, Box::new(look));
    }
}

fn look() {
    if !IS_WAITING.replace(false) {
        return;
    }
    let top = router::top();
    let found = VISITS.with_borrow_mut(|visits| {
        let last = visits.last.replace(top.clone());
        let path = |top: &Top| top.address.split('?').next().unwrap_or_default().to_string();
        // Something in the query, such as what is searched for, is no other screen.
        let key = |top: &Top| (top.id, path(top), top.title.clone(), top.tab);
        if last.as_ref().map(key) == Some(key(&top)) {
            return None;
        }
        let place = (top.id, path(&top));
        let is_known = visits.seen.contains(&place);
        if !is_known {
            visits.seen.push(place);
        }
        let is_return = is_known && last.is_some_and(|last| last.id != 0 && !router::is_open(last.id));
        visits.seen.retain(|(id, _)| *id == 0 || router::is_open(*id));
        let Top { address, title, is_sheet, .. } = top;
        let visit = Visit { route: router::pattern(&address), address, title, is_sheet, is_return };
        Some((visit, visits.handlers.clone()))
    });
    let Some((visit, handlers)) = found else { return };
    for (_, run) in handlers {
        guard(|| untrack(|| run(visit.clone())));
    }
}

fn watch(tabs: &mut Tabs) {
    let selected = *tabs.selected.get_or_insert_with(|| signal(0));
    let titles: Vec<_> = tabs
        .children
        .iter()
        .filter_map(|child| if let Node::Tab(tab) = child { Some(tab.title.clone()) } else { None })
        .collect();
    effect(move || {
        let tab = selected.get();
        router::chose_tab(Some((tab, titles.get(tab).cloned().unwrap_or_default())));
    });
    // Another screen may take their place, such as one to sign in.
    on_cleanup(|| router::chose_tab(None));
}

/// Runs for every screen that the user sees: the first one, a pushed one,
/// another tab, a sheet, and the screen below when one of them has closed.
///
/// ```
/// use uxide::prelude::*;
///
/// fn track(event: &str, name: &str) {
///     println!("{event}: {name}"); // to the service that you use
/// }
///
/// #[component]
/// fn App() -> impl IntoView {
///     on_screen(|screen| track("screen", screen.name()));
///     ux! {
///         Stack {
///             title: "Orders",
///             Button { on_click: || push("New order", || ux! { Text { "What?" } }), "New" }
///         }
///     }
/// }
/// # uxide::headless::Headless::mount(App);
/// ```
///
/// Call it in the root component, before `ux!`. With [`routes`](crate::routes)
/// every screen has an address and [`Visit::route`] is the best name; without them
/// it is the title.
#[track_caller]
pub fn on_screen(run: impl Fn(&Visit) + 'static) {
    let elsewhere = crate::patches::inside::elsewhere();
    if elsewhere.is_none() {
        HOOKS.set(Some(Hooks { moved: wait, settle: look, tabs: watch }));
    }
    let id = NEXT.replace(NEXT.get() + 1);
    let run: Handler = Rc::new(handler_with("on_screen", move |visit: Visit| run(&visit)));
    VISITS.with_borrow_mut(|visits| visits.handlers.push((id, run)));
    on_cleanup(move || {
        let _ = VISITS.try_with(|visits| visits.borrow_mut().handlers.retain(|(own, _)| *own != id));
    });
    match elsewhere {
        Some(elsewhere) => (elsewhere.wants_visits)(),
        None => wait(),
    }
}

/// In a package: the user sees another screen of the app.
pub fn visited(address: String, route: &'static str, title: String, is_sheet: bool, is_return: bool) {
    let handlers = VISITS.with_borrow(|visits| visits.handlers.clone());
    let visit = Visit { address, route, title, is_sheet, is_return };
    for (_, run) in handlers {
        guard(|| untrack(|| run(visit.clone())));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::Visit;
    use crate::headless::Headless;
    use crate::prelude::*;

    type Log = Rc<RefCell<Vec<String>>>;

    fn note(log: &Log) -> impl Fn(&Visit) + 'static {
        let log = log.clone();
        move |visit| {
            let kind = if visit.is_sheet() { " in a sheet" } else { "" };
            let again = if visit.is_return() { " again" } else { "" };
            log.borrow_mut().push(format!("{}{kind}{again}", visit.name()));
        }
    }

    #[test]
    fn what_takes_the_place_of_tabs_is_a_screen_of_its_own() {
        let (log, signed_in) = (Log::default(), signal(true));
        let run = note(&log);
        let app = Headless::mount(move || {
            on_screen(run);
            ux! {
                if signed_in.get() {
                    Tabs { Tab { title: "News", Text { "News" } } Tab { title: "Profile", Text { "Me" } } }
                } else {
                    Stack { title: "Sign in", Button { on_click: || push("Forgot", || "Ask"), "Forgot" } }
                }
            }
        });
        app.advance(0);
        app.select_tab("Profile");
        app.advance(0);
        signed_in.set(false);
        app.advance(0);
        app.click("Forgot");
        app.advance(0);
        app.back();
        app.advance(0);
        assert_eq!(*log.borrow(), ["News", "Profile", "Sign in", "Forgot", "Sign in again"]);
    }

    #[test]
    fn screens_without_addresses_are_told_by_their_titles() {
        let log = Log::default();
        let run = note(&log);
        let app = Headless::mount(move || {
            on_screen(run);
            let details = || ux! { Button { on_click: || sheet(|| ux! { Text { "Help" } }), "Help" } };
            ux! {
                Tabs {
                    Tab {
                        title: "News",
                        Stack { title: "All news", Button { on_click: move || push("Article", details), "Read" } }
                    }
                    Tab { title: "Profile", Text { "Me" } }
                }
            }
        });
        app.advance(0);
        app.click("Read");
        app.click("Help");
        app.swipe_away_sheet();
        app.select_tab("Profile");
        app.select_tab("News");
        app.back();
        assert_eq!(
            *log.borrow(),
            ["News", "Article", " in a sheet", "Article again", "Profile", "Article", "News again"]
        );
    }

    #[derive(Route, Clone, PartialEq)]
    enum Page {
        #[route("/")]
        Home,
        #[route("/orders/{id}?from={from}")]
        Order { id: u32, from: Option<String> },
    }

    #[test]
    fn a_screen_with_an_address_is_told_once_and_by_its_route() {
        let paths = Rc::new(RefCell::new(Vec::new()));
        let seen = paths.clone();
        let app = Headless::mount(move || {
            on_screen(move |visit| seen.borrow_mut().push((visit.route().to_string(), visit.path().to_string())));
            routes(
                || Page::Home,
                |page| {
                    if let Page::Order { id, .. } = page {
                        push(format!("Order {id}"), move || ux! { Text { "Order {id}" } });
                    }
                },
            );
            ux! {
                Stack {
                    title: "Home",
                    Button { on_click: || go(Page::Order { id: 7, from: Some("ad".into()) }), "Order" }
                }
            }
        });
        app.click("Order");
        app.back();
        let found = paths.borrow().clone();
        let found: Vec<_> = found.iter().map(|(route, path)| (route.as_str(), path.as_str())).collect();
        assert_eq!(found, [("/", "/"), ("/orders/{id}", "/orders/7"), ("/", "/")]);
    }
}
