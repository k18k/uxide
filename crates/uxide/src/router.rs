//! Addresses for screens: `/orders/7` opens the same screen from a link, from
//! the browser's address bar and from the app's own code.
//!
//! ```
//! use uxide::headless::Headless;
//! use uxide::prelude::*;
//!
//! #[derive(Route)]
//! enum Page {
//!     #[route("/")]
//!     Home,
//!     #[route("/orders/{id}")]
//!     Order { id: u32 },
//! }
//!
//! #[component]
//! fn App() -> impl IntoView {
//!     routes(
//!         || Page::Home,
//!         |page| match page {
//!             Page::Home => {}
//!             Page::Order { id } => push("Order", move || ux! { Text { "Order {id}" } }),
//!         },
//!     );
//!     ux! { Stack { title: "Home", Text { "Home" } } }
//! }
//!
//! let app = Headless::mount(App);
//! app.open_link("https://example.com/orders/7");
//! assert_eq!(app.texts(), ["Order 7"]);
//! assert_eq!(app.address(), "/orders/7");
//! app.back();
//! assert_eq!(app.address(), "/");
//! ```
//!
//! A backend tells the router about links ([`open_link`]) and, on the web,
//! about moves through the browser's history ([`travel`]). The router tells
//! the backend when the user is somewhere else ([`Place`]).

use std::cell::{OnceCell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::sync::Mutex;

use crate::context::Context;
use crate::platform::{platform, try_platform};
use crate::reactive::{Signal, effect, on_cleanup, permanent_signal, untrack};

/// The screens of an app that have an address. Derive it on an enum:
/// `#[route("/orders/{id}")]` gives a variant its address.
pub trait Route: Sized + 'static {
    /// The route an address stands for, or `None` if there is none.
    fn from_address(address: &str) -> Option<Self>;
    /// The address of this route, starting with `/`.
    fn address(&self) -> String;
    /// The address without the values in it, like `/orders/{id}`.
    fn pattern(&self) -> &'static str {
        ""
    }
}

/// A value that can be a part of an address.
pub trait RouteValue: Sized {
    fn read(text: &str) -> Option<Self>;
    fn write(&self) -> String;
}

macro_rules! route_values {
    ($($kind:ty),*) => {
        $(impl RouteValue for $kind {
            fn read(text: &str) -> Option<Self> {
                text.parse().ok()
            }

            fn write(&self) -> String {
                self.to_string()
            }
        })*
    };
}
route_values!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, f32, f64, bool, char, String);

/// An address taken apart. Used by the code `#[derive(Route)]` generates.
#[doc(hidden)]
#[derive(Debug, Default, PartialEq)]
pub struct Address {
    parts: Vec<String>,
    query: Vec<(String, String)>,
}

impl Address {
    pub fn parse(address: &str) -> Address {
        let address = address.split('#').next().unwrap_or_default();
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        Address {
            parts: path.split('/').filter(|part| !part.is_empty()).map(|part| decode(part, false)).collect(),
            query: query
                .split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                    (decode(name, true), decode(value, true))
                })
                .collect(),
        }
    }

    /// Whether the path has these parts; `None` stands for any part.
    pub fn matches(&self, pattern: &[Option<&str>]) -> bool {
        self.parts.len() == pattern.len()
            && self.parts.iter().zip(pattern).all(|(part, wanted)| wanted.is_none_or(|wanted| wanted == part))
    }

    pub fn part<T: RouteValue>(&self, index: usize) -> Option<T> {
        T::read(self.parts.get(index)?)
    }

    pub fn query<T: RouteValue>(&self, name: &str) -> Option<T> {
        self.query.iter().find(|(own, _)| own == name).and_then(|(_, value)| T::read(value))
    }

    pub fn with(mut self, part: impl RouteValue) -> Self {
        self.parts.push(part.write());
        self
    }

    pub fn add_query<T: RouteValue>(mut self, name: &str, value: Option<&T>) -> Self {
        if let Some(value) = value {
            self.query.push((name.to_string(), value.write()));
        }
        self
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.parts.is_empty() {
            f.write_str("/")?;
        }
        for part in &self.parts {
            write!(f, "/{}", encode(part))?;
        }
        for (index, (name, value)) in self.query.iter().enumerate() {
            write!(f, "{}{}={}", if index == 0 { '?' } else { '&' }, encode(name), encode(value))?;
        }
        Ok(())
    }
}

/// Writes everything but plain letters, digits and `-._~` as `%41`.
pub(crate) fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub(crate) fn decode(text: &str, in_query: bool) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .filter(|_| bytes[index] == b'%')
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match hex {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(if in_query && bytes[index] == b'+' { b' ' } else { bytes[index] });
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Where the user is: what the browser's history remembers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    /// The address of the top screen, or empty in an app without [`routes`].
    pub address: String,
    /// The address under the screens that were pushed: a tab, say.
    pub base: String,
    /// The screens and sheets on top of it.
    pub screens: Vec<u64>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// Opened with `push`.
    Pushed,
    /// Opened with `replace`: there is no way back from it.
    Replaced,
    Sheet,
}

struct Open {
    id: u64,
    kind: Kind,
    /// The address under it when it was opened.
    base: String,
    address: Option<String>,
    title: String,
    /// The tab that was chosen when it was opened.
    tab: usize,
}

/// The screen that the user sees.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Top {
    /// 0 for one that was not opened over another.
    pub id: u64,
    pub address: String,
    pub title: String,
    pub is_sheet: bool,
    pub tab: usize,
}

/// Opens an address and returns it as the app writes it; `None` if the app
/// has no such address.
type OpenAddress = Rc<dyn Fn(&str) -> Option<String>>;
type PatternOf = fn(&str) -> Option<&'static str>;

/// Who opens an address.
#[derive(Clone)]
enum Opens {
    App(OpenAddress),
    /// A package has the whole app. It answers with [`end_move`] when its screens are there.
    #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
    Package(Rc<dyn Fn(&str)>),
}

#[derive(Default)]
struct Router {
    last_id: u64,
    screens: Vec<Open>,
    base: String,
    /// The app's own function, and an id that tells whose it is.
    open: Option<(u64, Opens)>,
    pattern: Option<PatternOf>,
    /// The routes of addresses that a package has named.
    #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
    named: std::collections::HashMap<String, &'static str>,
    /// The tab on screen, and the name of what is under all opened screens. Known
    /// only if somebody asked for it with [`on_screen`](crate::on_screen).
    tab: Option<(usize, String)>,
    title: String,
    /// Above zero while several steps make up one move.
    paused: usize,
}

thread_local! {
    static ROUTER: RefCell<Router> = RefCell::new(Router::default());
    static ADDRESS: OnceCell<Signal<String>> = const { OnceCell::new() };
}

fn address_signal() -> Signal<String> {
    ADDRESS.with(|cell| *cell.get_or_init(|| permanent_signal(String::new())))
}

impl Router {
    fn fresh_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn place(&self) -> Place {
        let here = |screen: &&Open| screen.kind == Kind::Sheet || screen.base == self.base;
        let address = self.screens.iter().rev().filter(here).find_map(|screen| screen.address.clone());
        Place {
            address: address.unwrap_or_else(|| self.base.clone()),
            base: self.base.clone(),
            screens: self
                .screens
                .iter()
                .filter(here)
                .filter(|screen| screen.kind != Kind::Replaced)
                .map(|screen| screen.id)
                .collect(),
        }
    }
}

/// The screen that the user sees.
pub(crate) fn top() -> Top {
    ROUTER.with_borrow(|router| {
        let tab = router.tab.as_ref().map_or(0, |(tab, _)| *tab);
        let here = |screen: &&Open| screen.kind == Kind::Sheet || (screen.base == router.base && screen.tab == tab);
        match router.screens.iter().rev().find(here) {
            Some(open) => Top {
                id: open.id,
                address: open.address.clone().unwrap_or_default(),
                title: open.title.clone(),
                is_sheet: open.kind == Kind::Sheet,
                tab,
            },
            None => Top {
                id: 0,
                address: router.base.clone(),
                title: router.tab.as_ref().map_or(&router.title, |(_, title)| title).clone(),
                is_sheet: false,
                tab,
            },
        }
    })
}

pub(crate) fn is_open(id: u64) -> bool {
    ROUTER.with_borrow(|router| router.screens.iter().any(|screen| screen.id == id))
}

/// The route of an address, as the app wrote it on its enum. Without the part
/// after the `?`, which says nothing about the kind of the screen.
pub(crate) fn pattern(address: &str) -> &'static str {
    #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
    if let Some(named) = ROUTER.with_borrow(|router| router.named.get(address).copied()) {
        return named.split('?').next().unwrap_or_default();
    }
    let found = ROUTER.with_borrow(|router| router.pattern).and_then(|pattern| pattern(address));
    found.and_then(|pattern| pattern.split('?').next()).unwrap_or_default()
}

/// Notes the tab on screen with its title, for [`top`]; `None` when the tabs are gone.
pub(crate) fn chose_tab(tab: Option<(usize, String)>) {
    // At the end of the app the router may be gone.
    let _ = ROUTER.try_with(|router| {
        if let Ok(mut router) = router.try_borrow_mut() {
            router.tab = tab;
        }
    });
    crate::visits::moved();
}

/// Notes the title of a `Stack`: the name of what is under all opened screens, or
/// of the sheet that it is in.
pub(crate) fn begin_stack(title: &str) {
    ROUTER.with_borrow_mut(|router| match router.screens.last_mut() {
        Some(open) if open.title.is_empty() => open.title = title.to_string(),
        Some(_) => {}
        None => router.title = title.to_string(),
    });
    crate::visits::moved();
}

/// Where the user is now.
pub fn place() -> Place {
    ROUTER.with_borrow(Router::place)
}

/// The address of the screen the user sees, like `/orders/7`. Reactive. It is
/// empty in an app that does not call [`routes`].
pub fn address() -> String {
    address_signal().get()
}

/// Forgets the previous app. Called when a backend starts.
pub(crate) fn reset() {
    ROUTER.with_borrow_mut(|router| *router = Router { last_id: router.last_id, ..Router::default() });
    address_signal().set(String::new());
}

/// The way to the screen that was shown before a hot reload.
struct Trail {
    base: String,
    /// What was opened on top of it, one after the other.
    addresses: Vec<String>,
}

/// In a package the app itself knows the address.
pub(crate) fn is_at(address: &str) {
    if address_signal().get_untracked() != address {
        address_signal().set(address.to_string());
    }
}

thread_local! {
    static TRAIL: RefCell<Option<Trail>> = const { RefCell::new(None) };
}

/// Notes where the user is, before new code replaces the app.
pub(crate) fn remember() {
    let trail = ROUTER.with_borrow(|router| Trail {
        base: router.base.clone(),
        addresses: router.screens.iter().filter_map(|screen| screen.address.clone()).collect(),
    });
    if !trail.base.is_empty() || !trail.addresses.is_empty() {
        TRAIL.set(Some(trail));
    }
}

/// Where the user is, for [`set_trail`] after the page was loaded again.
#[cfg(any(test, target_arch = "wasm32", uxide_windows))]
pub(crate) fn trail() -> serde_json::Value {
    remember();
    TRAIL.take().map_or(serde_json::Value::Null, |trail| serde_json::json!([trail.base, trail.addresses]))
}

#[cfg(any(test, target_arch = "wasm32", uxide_windows))]
pub(crate) fn set_trail(written: &serde_json::Value) {
    if let Ok((base, addresses)) = serde_json::from_value(written.clone()) {
        TRAIL.set(Some(Trail { base, addresses }));
    }
}

/// Opens in the new code what [`remember`] noted. Screens without an address
/// stay closed: only the old code knows how to build them.
pub(crate) fn restore() {
    let Some(trail) = TRAIL.take() else { return };
    as_one_move(|| {
        if place().base != trail.base {
            show(&trail.base);
        }
        for address in &trail.addresses {
            show(address);
        }
    });
}

/// The address for a crash report, which must not borrow anything.
static LAST_ADDRESS: Mutex<String> = Mutex::new(String::new());

pub(crate) fn last_address() -> String {
    LAST_ADDRESS.try_lock().map(|address| address.clone()).unwrap_or_default()
}

/// Tells whoever shows the address that it may be another one.
fn changed() {
    let (place, paused) = ROUTER.with_borrow(|router| (router.place(), router.paused > 0));
    if let Ok(mut last) = LAST_ADDRESS.lock() {
        last.clone_from(&place.address);
    }
    if crate::patches::inside::elsewhere().is_none() {
        is_at(&place.address);
    }
    if !paused {
        platform().place_changed(&place);
        crate::visits::moved();
    }
}

/// Runs a move made of several steps and reports it once.
fn as_one_move<R>(run: impl FnOnce() -> R) -> R {
    /// Ends the pause also when app code panics.
    struct Pause;
    impl Drop for Pause {
        fn drop(&mut self) {
            ROUTER.with_borrow_mut(|router| router.paused -= 1);
        }
    }
    ROUTER.with_borrow_mut(|router| router.paused += 1);
    let pause = Pause;
    let result = run();
    drop(pause);
    changed();
    result
}

/// Notes that the screen being built is open, until it is removed.
pub(crate) fn opened(kind: Kind, title: String) {
    let id = ROUTER.with_borrow_mut(|router| {
        let id = router.fresh_id();
        let tab = router.tab.as_ref().map_or(0, |(tab, _)| *tab);
        router.screens.push(Open { id, kind, base: router.base.clone(), address: None, title, tab });
        id
    });
    on_cleanup(move || {
        ROUTER.with_borrow_mut(|router| router.screens.retain(|screen| screen.id != id));
        changed();
    });
    changed();
}

/// Gives the app's screens addresses. Call it in the root component, once.
///
/// - `current` says which route is shown while no screen is pushed: the
///   selected tab, or the page a sidebar chose. It is reactive.
/// - `open` shows a route: it changes those same signals, and calls [`crate::push`]
///   for a screen on top. It runs for [`go`], for links from other apps and
///   for what is typed into the browser's address bar.
pub fn routes<R: Route>(current: impl Fn() -> R + 'static, open: impl Fn(R) + 'static) {
    let context = Context::current();
    let open: OpenAddress = Rc::new(move |address| {
        let route = R::from_address(address)?;
        let address = route.address();
        context.run(|| untrack(|| open(route)));
        Some(address)
    });
    let owner = ROUTER.with_borrow_mut(|router| {
        let owner = router.fresh_id();
        router.open = Some((owner, Opens::App(open)));
        router.pattern = Some(|address| R::from_address(address).map(|route| route.pattern()));
        owner
    });
    on_cleanup(move || {
        ROUTER.with_borrow_mut(|router| {
            // After a hot reload the new version of the app is already here.
            router.open.take_if(|(own, _)| *own == owner);
        });
    });
    if let Some(elsewhere) = crate::patches::inside::elsewhere() {
        effect(move || {
            let route = current();
            (elsewhere.is_at)(&route.address(), route.pattern());
        });
        return;
    }
    effect(move || {
        let base = current().address();
        let same = ROUTER.with_borrow_mut(|router| std::mem::replace(&mut router.base, base.clone()) == base);
        if !same {
            changed();
        }
    });
}

/// Runs the app's `open`; the last screen it opened gets the address.
/// Returns how many it opened, or `None` for an address the app does not have.
fn show(address: &str) -> Option<usize> {
    let (open, last_id) =
        ROUTER.with_borrow(|router| (router.open.as_ref().map(|(_, open)| open.clone()), router.last_id));
    let address = match open? {
        Opens::App(open) => open(address)?,
        #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
        Opens::Package(open) => {
            open(address);
            return None;
        }
    };
    Some(ROUTER.with_borrow_mut(|router| {
        let mut new: Vec<_> = router.screens.iter_mut().filter(|screen| screen.id > last_id).collect();
        if let Some(top) = new.last_mut() {
            top.address = Some(address);
        }
        new.len()
    }))
}

/// In a package: runs the app's own function for an address. Returns how the app writes
/// it, and its route.
#[cfg(target_os = "wasi")]
pub(crate) fn open_here(address: &str) -> Option<(String, String)> {
    let Some((_, Opens::App(open))) = ROUTER.with_borrow(|router| router.open.clone()) else { return None };
    let address = open(address)?;
    let route = pattern(&address).to_string();
    Some((address, route))
}

/// What a package that has the whole app tells about its addresses.
#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
pub(crate) mod of_package {
    use std::rc::Rc;

    use super::{Opens, ROUTER, changed, place, platform};

    /// Takes the routes of the app. Returns a number for [`leaves`].
    pub fn comes(open: impl Fn(&str) + 'static) -> u64 {
        ROUTER.with_borrow_mut(|router| {
            let owner = router.fresh_id();
            router.open = Some((owner, Opens::Package(Rc::new(open))));
            owner
        })
    }

    pub fn leaves(owner: u64) {
        let is_gone = ROUTER.with_borrow_mut(|router| {
            let is_own = router.open.take_if(|(own, _)| *own == owner).is_some();
            if is_own {
                router.named.clear();
                router.base.clear();
            }
            is_own
        });
        if is_gone {
            changed();
        }
    }

    pub fn is_at(address: String, route: &'static str) {
        let is_same = ROUTER.with_borrow_mut(|router| {
            router.named.insert(address.clone(), route);
            std::mem::replace(&mut router.base, address.clone()) == address
        });
        if !is_same {
            changed();
        }
    }

    /// The steps up to [`end_move`] are one move. Returns what that wants to know.
    pub fn begin_move() -> u64 {
        ROUTER.with_borrow_mut(|router| {
            router.paused += 1;
            router.last_id
        })
    }

    /// The last screen that has opened since [`begin_move`] gets the address.
    pub fn end_move(last_id: u64, opened: Option<(String, &'static str)>) {
        let is_below = opened.is_some_and(|(address, route)| {
            ROUTER.with_borrow_mut(|router| {
                router.named.insert(address.clone(), route);
                let new = router.screens.iter_mut().rfind(|screen| screen.id > last_id);
                new.map(|screen| screen.address = Some(address)).is_none()
            })
        });
        if is_below && !place().screens.is_empty() {
            platform().pop_to_root();
        }
        ROUTER.with_borrow_mut(|router| router.paused = router.paused.saturating_sub(1));
        changed();
    }
}

/// Opens a route, as a link to its address would. In a debug build an error says so when the
/// app has no [`routes`] that take it.
pub fn go(route: impl Route) {
    let address = route.address();
    if !open_address(&address)
        && cfg!(debug_assertions)
        && let Some(platform) = try_platform()
    {
        platform.show_error(&why_not(&address));
    }
}

/// Why nothing has opened. Without it a tap just does nothing, and everything looks at fault but the routes.
fn why_not(address: &str) -> String {
    if ROUTER.with_borrow(|router| router.open.is_some()) {
        format!("The app has no route for `{address}`: no address of the enum in `routes(…)` is like that.")
    } else {
        format!("Nothing can open `{address}`: call `routes(…)` in the root component.")
    }
}

/// Opens an address. Returns whether the app has it.
pub fn open_address(address: &str) -> bool {
    if let Some(elsewhere) = crate::patches::inside::elsewhere() {
        (elsewhere.open)(address);
        return true;
    }
    #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
    if let Some((_, Opens::Package(open))) = ROUTER.with_borrow(|router| router.open.clone()) {
        open(address);
        return true;
    }
    as_one_move(|| {
        let opened = show(address);
        if opened == Some(0) && !place().screens.is_empty() {
            // The address is what lies under the pushed screens.
            platform().pop_to_root();
        }
        opened.is_some()
    })
}

/// Opens a link that another app or the system handed over: an address on the
/// web, or one with the app's own scheme, like `myapp://orders/7` or `com.example.app:/orders/7`.
pub fn open_link(link: &str) -> bool {
    let address = match link.split_once("://") {
        Some(("http" | "https", rest)) => match rest.find(['/', '?']) {
            Some(start) => rest[start..].to_string(),
            None => "/".to_string(),
        },
        Some((_, rest)) => format!("/{}", rest.trim_start_matches('/')),
        // With one slash, as RFC 8252 has it for signing in.
        None => match link.split_once(":/") {
            Some((scheme, rest)) if !scheme.contains(['/', '?', '#']) => format!("/{rest}"),
            _ => link.to_string(),
        },
    };
    let is_open = as_one_move(|| {
        let sheets = ROUTER.with_borrow(|router| router.screens.iter().filter(|open| open.kind == Kind::Sheet).count());
        for _ in 0..sheets {
            crate::dismiss();
        }
        open_address(&address)
    });
    // It comes from outside, so nobody in front of the app has made a mistake.
    if !is_open && cfg!(debug_assertions) {
        eprintln!("uxide: {}", why_not(&address));
    }
    is_open
}

/// Goes to a place the user has been to: a move through the browser's history.
pub fn travel(to: &Place) {
    as_one_move(|| {
        if place().base != to.base {
            show(&to.base);
        }
        while let Some(top) = place().screens.last().copied()
            && !to.screens.contains(&top)
        {
            let sheet = ROUTER
                .with_borrow(|router| router.screens.iter().any(|open| open.id == top && open.kind == Kind::Sheet));
            if sheet {
                crate::sheets::leave();
            } else {
                platform().pop();
            }
            if place().screens.last() == Some(&top) {
                break;
            }
        }
        if place().address != to.address {
            show(&to.address);
        }
    });
}

/// Runs a change that may replace the app's whole layout, and with it the
/// screens that were open; the one the user was looking at opens again.
pub(crate) fn keep_address(change: impl FnOnce()) {
    // What is around a package looks after it.
    if crate::patches::inside::elsewhere().is_some() || ROUTER.with_borrow(|router| router.open.is_none()) {
        return change();
    }
    as_one_move(|| {
        let before = place().address;
        change();
        if place().address != before {
            show(&before);
        }
    });
}
