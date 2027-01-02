//! A backend with no screen, for tests. It mounts a component the same way a
//! native backend does: every node is created once, and each reactive
//! property gets its own effect that writes straight into that one node.
//!
//! ```
//! use uxide::headless::Headless;
//! use uxide::prelude::*;
//!
//! let app = Headless::mount(|| ux! { Text { "Hello" } });
//! assert_eq!(app.texts(), ["Hello"]);
//! ```

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::canvas::{Point, Shape, Size};
use crate::handles::ScrollTo;
use crate::header::Header;
use crate::language::words;
use crate::module::{Cancel, NativeCall};
use crate::permissions::Permission;
use crate::platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, Response, guard, set_platform, swap_platform,
};
use crate::reactive::{Scope, Signal, effect, hot, signal};
use crate::router;
use crate::view::{Drag, IntoView, KeyedRows, Node, Pinch, Prop, Refresh, Scrolling};
use crate::window::{AppState, set_app_state, set_keyboard_visible, set_window_size};

/// A mounted app.
pub struct Headless {
    state: Rc<State>,
}

/// A timer waiting to fire: the delay left, and what to run.
type Timer = (u32, Box<dyn FnOnce()>);

struct OpenSheet {
    id: u64,
    over_cover: bool,
    screen: Screen,
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
type Databases = Rc<RefCell<HashMap<(bool, String), crate::database::sqlite::Connection>>>;

#[derive(Default)]
struct State {
    me: RefCell<Weak<State>>,
    root: RefCell<Option<Screen>>,
    /// Screens of an app that pushes without a `Stack`.
    loose: Pile,
    /// Open sheets, topmost last.
    sheets: RefCell<Vec<OpenSheet>>,
    /// Screens over everything, by their id.
    covers: RefCell<Vec<(u64, Screen)>>,
    timers: RefCell<Vec<Timer>>,
    locale: RefCell<String>,
    env: RefCell<HashMap<String, String>>,
    /// What the user has allowed, by the name of the permission.
    access: RefCell<HashMap<String, &'static str>>,
    /// The app's own folder, which goes away with the test.
    folder: RefCell<Option<PathBuf>>,
    shared: RefCell<Vec<String>>,
    /// The time, in milliseconds; moved by `advance`.
    clock: Cell<f64>,
    /// When `clock` was 0, in milliseconds since 1970.
    epoch: Cell<f64>,
    /// HTTP requests waiting for an answer.
    requests: RefCell<Vec<(Request, HttpDone)>>,
    /// Every HTTP request the app has made.
    sent: RefCell<Vec<Request>>,
    /// Dialogs on screen, oldest first: their text and the confirm action.
    dialogs: RefCell<Vec<(Dialog, Option<Confirmed>)>>,
    storage: RefCell<HashMap<String, String>>,
    opened: RefCell<Vec<String>>,
    clipboard: RefCell<Option<String>>,
    haptics: Cell<usize>,
    window_title: RefCell<Option<String>>,
    errors: RefCell<Vec<String>>,
    /// Calls of native modules without an answer yet, and all calls ever made.
    native: RefCell<Vec<(u64, NativeCall)>>,
    /// The streams that a `Service` has opened, by the number of their call.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
    streams: RefCell<HashMap<u64, crate::rpc::Chunks>>,
    native_log: RefCell<Vec<String>>,
    calls: RefCell<Vec<SystemCall>>,
    /// The databases of [`Headless::use_database`]: whether one is encrypted, and its name.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    databases: RefCell<Option<Databases>>,
    /// What the next call of a database is answered with in place of its rows.
    database_error: RefCell<Option<String>>,
    missing_modules: RefCell<Vec<String>>,
}

/// The screens of a `Stack` on top of its first one, innermost last.
#[derive(Clone, Default)]
struct Pile {
    screens: Rc<RefCell<Vec<Screen>>>,
    /// Whether the lowest one took the place of the first, so that there is no
    /// way back from it.
    replaced: Rc<Cell<bool>>,
}

impl Pile {
    fn base(&self) -> usize {
        usize::from(self.replaced.get())
    }

    /// Takes away everything above the first `kept` screens.
    fn cut(&self, kept: usize) -> bool {
        let kept = kept.max(self.base());
        let mut screens = self.screens.borrow_mut();
        let kept = kept.min(screens.len());
        let gone = screens.split_off(kept);
        drop(screens);
        !gone.is_empty()
    }

    fn pop(&self) -> bool {
        let count = self.screens.borrow().len();
        self.cut(count.saturating_sub(1))
    }
}

struct Screen {
    header: Option<Header>,
    content: Mounted,
    _scope: Scope,
}

enum Mounted {
    Container {
        children: Vec<Mounted>,
        on_click: Option<Rc<dyn Fn()>>,
        disabled: Option<Bound<bool>>,
        gestures: Gestures,
    },
    /// A screen with a title bar. The first one of a `Stack` has the pile of
    /// those on top of it.
    Titled {
        header: Header,
        content: Box<Mounted>,
        pile: Option<Pile>,
    },
    Tabs {
        selected: Signal<usize>,
        children: Vec<Mounted>,
    },
    /// The children of an `if`, `match` or `for`, replaced when it changes.
    Region(Rc<RefCell<Region>>),
    /// The rows of a `for` with a `key`.
    Rows(Rc<RefCell<KeyedRows<Mounted>>>),
    /// With its `spans`, of which each can be a link.
    Text(Bound<String>, Option<Prop<Vec<crate::Span>>>),
    Button {
        label: Bound<String>,
        disabled: Bound<bool>,
        on_click: Option<Rc<dyn Fn()>>,
    },
    Input {
        placeholder: String,
        value: Option<Signal<String>>,
        on_submit: Option<Rc<dyn Fn()>>,
        focus: Rc<FieldFocus>,
    },
    Switch(Option<Signal<bool>>),
    Image {
        source: Bound<String>,
        alt: String,
    },
    /// A recycling list, mounted as a few reusable rows.
    List {
        count: Bound<usize>,
        rows: Vec<(Signal<usize>, Mounted)>,
        on_select: Option<Rc<dyn Fn(usize)>>,
        gestures: Gestures,
    },
    Tab {
        title: String,
        badge: Option<Bound<String>>,
        content: Box<Mounted>,
    },
    Icon(String),
    Canvas {
        shapes: Rc<RefCell<Vec<Shape>>>,
        on_hold: Option<Rc<dyn Fn(Option<Point>)>>,
    },
    /// A custom native element, by name.
    Native {
        name: String,
        data: Option<Bound<String>>,
        on_event: Option<crate::view::OnEvent>,
    },
    /// An element with a name or a state for screen readers.
    Named {
        label: Option<Bound<String>>,
        selected: Option<Bound<bool>>,
        node: Box<Mounted>,
    },
    /// An element with nothing to inspect.
    Other,
}

/// The focus of a text field, which one field at a time has.
struct FieldFocus {
    name: String,
    has_it: Cell<bool>,
    changed: Box<dyn Fn(bool)>,
}

thread_local! {
    static FOCUSED: RefCell<Option<std::rc::Weak<FieldFocus>>> = const { RefCell::new(None) };
}

/// Gives a field the focus, or takes it from all of them.
fn move_focus(to: Option<&Rc<FieldFocus>>) {
    let before = FOCUSED.take().and_then(|field| field.upgrade()).filter(|field| field.has_it.get());
    if let (Some(before), Some(to)) = (&before, to)
        && Rc::ptr_eq(before, to)
    {
        return FOCUSED.set(Some(Rc::downgrade(to)));
    }
    FOCUSED.set(to.map(Rc::downgrade));
    set_keyboard_visible(to.is_some());
    for (field, has_it) in [(before.as_ref(), false), (to, true)] {
        if let Some(field) = field {
            field.has_it.set(has_it);
            (field.changed)(has_it);
        }
    }
}

/// Starts loading again, and tells whether the wheel turns.
type Wheel = (Rc<dyn Fn()>, Rc<Cell<bool>>);

/// What a finger can do besides tapping.
#[derive(Default, Clone)]
struct Gestures {
    on_long_press: Option<Rc<dyn Fn()>>,
    on_drag: Option<Rc<dyn Fn(Drag)>>,
    on_pinch: Option<Rc<dyn Fn(Pinch)>>,
    on_swipe: Option<Rc<dyn Fn(usize)>>,
    on_move: Option<Rc<dyn Fn(usize, usize)>>,
    refresh: Option<Wheel>,
    /// Where a handle has asked it to scroll to.
    scrolled: Rc<Cell<Option<ScrollTo>>>,
}

impl Gestures {
    fn scrolled(scrolling: &Scrolling) -> Rc<Cell<Option<ScrollTo>>> {
        let place = Rc::new(Cell::new(None));
        if let Some(handle) = scrolling.handle {
            let place = place.clone();
            handle.bind(move |wanted| place.set(Some(wanted)));
        }
        place
    }

    fn refresh(refresh: &Refresh) -> Option<Wheel> {
        let turning = Rc::new(Cell::new(false));
        let stopped = turning.clone();
        let start = refresh.connect(move || stopped.set(false))?;
        let started = turning.clone();
        let pull = move || {
            started.set(true);
            start();
        };
        Some((Rc::new(pull), turning))
    }
}

#[derive(Default)]
struct Region {
    children: Vec<Mounted>,
    /// Owns the effects of the current children and the state of the
    /// components among them, so both end with them.
    _scope: Option<(Scope, Scope)>,
    swaps: usize,
}

/// A value kept up to date by an effect, as a native property would be.
#[derive(Clone, Default)]
struct Bound<T> {
    value: Rc<RefCell<T>>,
    writes: Rc<Cell<usize>>,
}

impl<T: Clone + Default + 'static> Bound<T> {
    fn new(source: &Prop<T>) -> Self {
        let bound = Bound::default();
        let target = bound.clone();
        source.bind(move |value| {
            *target.value.borrow_mut() = value;
            target.writes.set(target.writes.get() + 1);
        });
        bound
    }

    fn get(&self) -> T {
        self.value.borrow().clone()
    }
}

/// How many reusable rows the headless list keeps, like a screen that fits five.
const VISIBLE_ROWS: usize = 5;

impl Platform for State {
    fn push(&self, title: String, build: BuildScreen) {
        let pile = self.pile();
        let screen = Screen::titled(title, build);
        pile.screens.borrow_mut().push(screen);
    }

    fn pop(&self) {
        self.pile().pop();
    }

    fn pop_to_root(&self) {
        self.pile().cut(0);
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let pile = self.pile();
        let screen = Screen::titled(title, build);
        let old = pile.screens.replace(vec![screen]);
        pile.replaced.set(true);
        drop(old);
    }

    fn sheet(&self, id: u64, over_cover: bool, build: BuildScreen) {
        let screen = Screen::new(build);
        self.sheets.borrow_mut().push(OpenSheet { id, over_cover, screen });
    }

    fn cover(&self, id: u64, build: BuildScreen) {
        let screen = Screen::new(build);
        self.covers.borrow_mut().push((id, screen));
    }

    fn uncover(&self, id: u64) {
        let mut covers = self.covers.borrow_mut();
        let position = covers.iter().position(|(own, _)| *own == id);
        let gone = position.map(|position| covers.remove(position));
        drop(covers);
        drop(gone);
    }

    fn dismiss_sheet(&self, id: u64) {
        let mut sheets = self.sheets.borrow_mut();
        let position = sheets.iter().position(|sheet| sheet.id == id);
        let closed = position.map(|position| sheets.remove(position));
        drop(sheets);
        drop(closed);
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        self.timers.borrow_mut().push((milliseconds, done));
    }

    fn now(&self) -> f64 {
        self.clock.get()
    }

    fn locale(&self) -> String {
        let locale = self.locale.borrow();
        if locale.is_empty() { "en-US".to_string() } else { locale.clone() }
    }

    fn share(&self, text: &str) {
        self.shared.borrow_mut().push(text.to_string());
    }

    fn asset(&self, path: &str) -> String {
        format!("asset:{path}")
    }

    fn http(&self, request: Request, done: HttpDone) {
        if let Some(file) = crate::assets::read_for_test(&request.url) {
            return done(file.map(|contents| Response::new(200).with_body(contents)));
        }
        self.sent.borrow_mut().push(request.clone());
        self.requests.borrow_mut().push((request, done));
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        self.dialogs.borrow_mut().push((dialog.clone(), confirmed));
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        self.storage.borrow().get(key).cloned()
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        match value {
            Some(value) => self.storage.borrow_mut().insert(key.into(), value.into()),
            None => self.storage.borrow_mut().remove(key),
        };
    }

    fn hide_keyboard(&self) {
        move_focus(None);
    }

    fn env(&self, name: &str) -> Option<String> {
        self.env.borrow().get(name).cloned()
    }

    fn folder(&self, kind: Folder) -> Option<PathBuf> {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let own = self
            .folder
            .borrow_mut()
            .get_or_insert_with(|| {
                let number = LAST.fetch_add(1, Ordering::Relaxed);
                std::env::temp_dir().join(format!("uxide-test-{}-{number}", std::process::id()))
            })
            .clone();
        Some(own.join(if kind == Folder::Data { "data" } else { "cache" }))
    }

    fn timestamp(&self) -> f64 {
        self.epoch.get() + self.clock.get()
    }

    /// A test has no time zone, and its clock starts in 1970.
    fn local_time(&self, at: Option<f64>) -> String {
        crate::dates::utc(at.unwrap_or_else(|| self.timestamp()))
    }

    fn open_app_settings(&self) {
        self.open_url("app-settings:");
    }

    fn open_url(&self, url: &str) {
        self.opened.borrow_mut().push(url.to_string());
    }

    fn clipboard_set(&self, text: &str) {
        *self.clipboard.borrow_mut() = Some(text.to_string());
    }

    fn set_window_title(&self, title: Option<&str>) {
        *self.window_title.borrow_mut() = title.map(str::to_string);
    }

    fn haptic(&self) {
        self.haptics.set(self.haptics.get() + 1);
    }

    fn has_module(&self, module: &str) -> bool {
        !self.missing_modules.borrow().iter().any(|missing| missing == module)
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        let id = self.native_log.borrow().len() as u64;
        if call.module == "Formats" {
            let text = crate::format::plain(&argument(&call, "what"));
            (call.reply)(&uxv::json!({ "Ok": text }).to_string());
            return Box::new(|| {});
        }
        if let Some(name) = call.module.strip_prefix("Access").filter(|_| call.function == "access") {
            let asks = argument(&call, "ask") == true;
            let set = self.access.borrow().get(name).copied();
            // Somebody who was not told otherwise says yes.
            let answer = set.unwrap_or(if asks { "granted" } else { "notAsked" });
            if asks {
                self.access.borrow_mut().insert(name.to_string(), answer);
            }
            (call.reply)(&uxv::json!({ "Ok": answer }).to_string());
            return Box::new(|| {});
        }
        self.native_log.borrow_mut().push(format!("{}.{}({})", call.module, call.function, call.arguments));
        if call.module == "Calls" {
            self.hear_of_call(&call);
        }
        self.native.borrow_mut().push((id, call));
        let state = self.me.borrow().clone();
        Box::new(move || {
            if let Some(state) = state.upgrade() {
                state.native.borrow_mut().retain(|(own, _)| *own != id);
            }
        })
    }

    fn show_error(&self, message: &str) {
        self.errors.borrow_mut().push(message.to_string());
    }
}

/// A call that the system knows of.
struct SystemCall {
    id: String,
    link: String,
    /// The system keeps it after the answer.
    stays: bool,
    is_answered: bool,
}

fn say_of_call(id: &str, what: &str) {
    crate::wake::woken(&format!("call\n{}", uxv::json!({ "id": id, "what": what })), |_| ());
}

impl State {
    /// What iOS does with the calls of [`Ringing`](crate::ringing::Ringing).
    fn hear_of_call(&self, call: &NativeCall) {
        let text = |value: uxv::Json<'static>| value.as_text().unwrap_or_default().to_string();
        let id = text(argument(call, "id"));
        match call.function {
            "ring" | "call" => {
                let ring = argument(call, "ring");
                let id = text(ring["id"].clone());
                if self.calls.borrow().iter().any(|one| one.id == id) {
                    return;
                }
                let is_answered = call.function == "call";
                let (link, stays) = (text(ring["link"].clone()), ring["own_sound"] == true);
                self.calls.borrow_mut().push(SystemCall { id: id.clone(), link, stays, is_answered });
                if !is_answered {
                    say_of_call(&id, "rings");
                }
            }
            "stop" => self.calls.borrow_mut().retain(|one| one.id != id),
            "mute" if self.calls.borrow().iter().any(|one| one.id == id && one.is_answered) => {
                say_of_call(&id, if argument(call, "on") == true { "muted" } else { "unmuted" });
            }
            _ => {}
        }
    }

    /// The screens of the `Stack` the user is looking at.
    fn pile(&self) -> Pile {
        let last_in = |screen: &Screen| {
            let mut found = None;
            screen.content.visit(&mut |node| {
                if let Mounted::Titled { pile: Some(pile), .. } = node {
                    found = Some(pile.clone());
                }
            });
            found
        };
        let sheet = |over_cover: bool| {
            let sheets = self.sheets.borrow();
            sheets.iter().rev().filter(|sheet| sheet.over_cover == over_cover).find_map(|sheet| last_in(&sheet.screen))
        };
        let cover = || self.covers.borrow().iter().rev().find_map(|(_, screen)| last_in(screen));
        let root = || self.root.borrow().as_ref().and_then(last_in);
        sheet(true).or_else(cover).or_else(|| sheet(false)).or_else(root).unwrap_or_else(|| self.loose.clone())
    }
}

impl Screen {
    fn new(build: BuildScreen) -> Screen {
        let (content, scope) = Scope::run(|| mount(&build()));
        Screen { header: None, content, _scope: scope }
    }

    /// A screen in a `Stack`.
    fn titled(title: String, build: BuildScreen) -> Screen {
        let ((header, content), scope) = Scope::run(|| {
            let (header, node) = Header::build(title, build);
            (header, Mounted::Titled { header, content: Box::new(mount(&node)), pile: None })
        });
        Screen { header: Some(header), content, _scope: scope }
    }
}

thread_local! {
    /// How many apps a test has open.
    static LIVE: Cell<usize> = const { Cell::new(0) };
}

impl Drop for Headless {
    /// Closes the app's screens while it is still the one their cleanup talks to.
    fn drop(&mut self) {
        let is_last = LIVE.replace(LIVE.get() - 1) == 1;
        if std::thread::panicking() {
            // At the end of the thread they would panic once more, which ends all other tests too.
            if is_last {
                crate::tasks::abandon();
            }
            return;
        }
        let current = swap_platform(Some(self.state.clone()));
        let sheets = self.state.sheets.take();
        let covers = self.state.covers.take();
        let loose = self.state.loose.screens.take();
        let root = self.state.root.take();
        drop((covers, sheets, loose, root));
        // While everything is there that they use. Tasks do not know their app, so with the last one.
        if is_last {
            crate::tasks::forget_all();
        }
        drop(swap_platform(current));
        if let Some(folder) = self.state.folder.take() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// Runs async code to its end on this thread, for tests of a server.
pub fn wait_for<T>(work: impl Future<Output = T>) -> T {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::sync::Arc::new(Unpark(std::thread::current())).into();
    let mut work = std::pin::pin!(work);
    loop {
        if let std::task::Poll::Ready(answer) = work.as_mut().poll(&mut std::task::Context::from_waker(&waker)) {
            return answer;
        }
        std::thread::park();
    }
}

impl Headless {
    /// Runs `component` once and mounts what it returns.
    pub fn mount<V: IntoView>(component: impl FnOnce() -> V + 'static) -> Self {
        Self::mount_in("en-US", component)
    }

    /// Like [`mount`](Headless::mount), on a phone in another language, such as
    /// `pl-PL`.
    pub fn mount_in<V: IntoView>(locale: &str, component: impl FnOnce() -> V + 'static) -> Self {
        crate::permissions::forget();
        crate::screen::forget();
        crate::visits::forget();
        crate::frames::forget();
        crate::release::forget();
        let state = Rc::new(State::default());
        *state.me.borrow_mut() = Rc::downgrade(&state);
        *state.locale.borrow_mut() = locale.to_string();
        set_platform(state.clone());
        // The size of a phone, until the test says otherwise.
        set_window_size(390.0, 844.0);
        crate::window::set_reduced_motion(false);
        let root = Screen::new(Box::new(move || component().into_view()));
        *state.root.borrow_mut() = Some(root);
        crate::visits::settle();
        LIVE.set(LIVE.get() + 1);
        Headless { state }
    }

    /// Replaces the app with a new version of its root component, the way a
    /// hot reload does: signals created at the same places keep their values, and
    /// screens with an address open again.
    pub fn reload<V: IntoView>(&mut self, component: impl FnOnce() -> V + 'static) -> hot::Outcome {
        self.activate();
        router::remember();
        hot::begin();
        let root = Screen::new(Box::new(move || component().into_view()));
        // The new version is mounted; now the old one (and its effects) can go.
        let old = self.state.root.borrow_mut().replace(root);
        let pushed = std::mem::take(&mut *self.state.loose.screens.borrow_mut());
        let sheets = std::mem::take(&mut *self.state.sheets.borrow_mut());
        drop((old, pushed, sheets));
        router::restore();
        let outcome = hot::end();
        self.fire(|| {});
        outcome
    }

    /// Makes this app the one that `push`, `fetch_json` and friends talk to.
    /// Only needed when a test mounts several apps.
    pub fn activate(&self) {
        set_platform(self.state.clone());
    }

    /// Visits what the user sees: the top sheet, or else the selected tab with
    /// the top screen of its stack.
    fn visit(&self, visitor: &mut dyn FnMut(&Mounted)) {
        let sheets = self.state.sheets.borrow();
        let loose = self.state.loose.screens.borrow();
        let root = self.state.root.borrow();
        let covers = self.state.covers.borrow();
        let cover = covers.last().map(|(_, screen)| screen);
        // Those of the app are under the cover.
        let sheet = sheets.iter().rev().find(|sheet| cover.is_none() || sheet.over_cover).map(|sheet| &sheet.screen);
        if let Some(screen) = sheet.or(cover).or(loose.last()).or(root.as_ref()) {
            screen.content.visit(visitor);
        }
    }

    /// The user allows something in the settings, or will when asked. Without
    /// this they say yes when they are asked.
    pub fn grant(&self, permission: Permission) {
        self.set_access(permission, "granted");
    }

    /// The user has refused something, or will when asked.
    pub fn deny(&self, permission: Permission) {
        self.set_access(permission, "denied");
    }

    fn set_access(&self, permission: Permission, access: &'static str) {
        self.state.access.borrow_mut().insert(permission.name().to_string(), access);
        self.fire(crate::permissions::look_again);
    }

    /// Sets what [`crate::env`] returns. Nothing is set at the start, so an app
    /// that reads it at once does it in a component that is shown later.
    pub fn set_env(&self, name: &str, value: &str) {
        self.state.env.borrow_mut().insert(name.to_string(), value.to_string());
    }

    /// Opens a link as another app would hand it over: `https://…/orders/7` or
    /// `myapp://orders/7`. Returns whether the app has that address.
    pub fn open_link(&self, link: &str) -> bool {
        let mut is_open = false;
        self.fire(|| is_open = router::open_link(link));
        is_open
    }

    /// The address of the screen shown now; empty without [`crate::routes`].
    pub fn address(&self) -> String {
        router::place().address
    }

    /// Every call of a native module so far, like `Biometrics.unlock({"reason":"Sign in"})`.
    pub fn native_calls(&self) -> Vec<String> {
        self.state.native_log.borrow().clone()
    }

    /// Answers the oldest open call of a function, given as `Module.function`.
    /// For events, every reply is one more value. Returns whether there was one.
    pub fn reply_native(&self, function: &str, value: impl uxv::ToJson) -> bool {
        self.finish_native(function, &uxv::json!({ "Ok": value }))
    }

    /// Ends the page that [`sign_in`](crate::sign_in()) opened at this address,
    /// such as `notes://signed-in?code=abc`; the right `state` is added unless it
    /// has one, but not for [`sign_in_at`](crate::sign_in_at). An empty address means that the user closed the page.
    pub fn sign_in(&self, url: &str) -> bool {
        if url.is_empty() {
            return self.reply_native("SignIn.open", uxv::Json::Null);
        }
        let is_plain = {
            let open = self.state.native.borrow();
            let asked = open.iter().find(|(_, call)| (call.module, call.function) == ("SignIn", "open"));
            asked.is_some_and(|(_, call)| argument(call, "plain") == true)
        };
        let sign = if url.contains('?') { '&' } else { '?' };
        let url = if is_plain || url.contains("state=") { url.to_string() } else { format!("{url}{sign}state=test") };
        let redirect = url.split('?').next().unwrap_or_default();
        let answer = uxv::json!({ "url": url, "redirect": redirect, "state": "test", "verifier": "test" });
        self.reply_native("SignIn.open", answer)
    }

    /// A message that a server has sent arrives while the app is in front. Returns
    /// whether the system shows it: that is up to
    /// [`Notifications::on_message`](crate::Notifications::on_message). A tap on it
    /// is [`open_link`](Self::open_link) with its link.
    pub fn receive_push(&self, message: &crate::notifications::PushMessage) -> bool {
        let quiet = || self.state.native_log.borrow().iter().filter(|call| *call == "Push.quiet({})").count();
        let before = quiet();
        let listening: Vec<_> = {
            let open = self.state.native.borrow();
            let listening = open.iter().filter(|(_, call)| (call.module, call.function) == ("Push", "messages"));
            listening.map(|(_, call)| call.reply.clone()).collect()
        };
        let message = uxv::json!({ "Ok": message }).to_string();
        for reply in listening {
            self.fire(|| reply(&message));
        }
        quiet() == before
    }

    /// The user presses a button of a [`Notification`](crate::notifications::Notification), after writing `text` if
    /// it is one for that. Returns whether [`Notifications::on_button`](crate::Notifications::on_button) listens.
    pub fn press_notification(&self, id: &str, button: &str, text: &str) -> bool {
        let pressed = uxv::json!({ "id": id, "button": button, "text": text });
        self.fire(|| crate::wake::woken(&format!("button\n{pressed}"), |_| ()));
        crate::wake::hears("button")
    }

    /// What the user does to a call of the system: `answer`, `end`, `muted` or `unmuted`. Returns whether there is one.
    pub(crate) fn press_call(&self, what: &str) -> bool {
        let mut link = None;
        let said = {
            let mut calls = self.state.calls.borrow_mut();
            let Some(at) = calls.iter().position(|one| match what {
                "answer" => !one.is_answered,
                "end" => true,
                _ => one.is_answered,
            }) else {
                return false;
            };
            let id = calls[at].id.clone();
            match what {
                "answer" => {
                    link = Some(calls[at].link.clone());
                    calls[at].is_answered = true;
                    if !calls[at].stays {
                        calls.remove(at);
                    }
                    (id, "answered")
                }
                "end" => (id, if calls.remove(at).is_answered { "ended" } else { "declined" }),
                _ => (id, what),
            }
        };
        self.fire(|| say_of_call(&said.0, said.1));
        if let Some(link) = link {
            self.open_link(&link);
        }
        true
    }

    /// From now on a real SQLite answers every call of [`Database`](crate::Database), and of an
    /// encrypted one, also those that wait already. The databases are in memory, each app begins
    /// with none, and nothing is encrypted.
    ///
    /// ```
    /// use uxide::headless::Headless;
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Notes() -> impl IntoView {
    ///     let count = signal(0);
    ///     let add = move || spawn(async move {
    ///         let steps = vec![
    ///             Sql::new("CREATE TABLE IF NOT EXISTS notes (text)"),
    ///             Sql::new("INSERT INTO notes VALUES (?)").bind("Milk"),
    ///             Sql::new("SELECT count(*) FROM notes"),
    ///         ];
    ///         match Database::run("notes.db", steps).or(|| Err("not here".into())).await {
    ///             Ok(answers) => count.set(answers[2].read::<(i32,)>().unwrap()[0].0),
    ///             Err(error) => alert("Not saved", &error),
    ///         }
    ///     });
    ///     ux! { View { Button { on_click: add, "Add" } Text { "{count} notes" } } }
    /// }
    ///
    /// let app = Headless::mount(Notes);
    /// app.use_database();
    /// app.click("Add");
    /// assert_eq!(app.texts(), ["1 notes"]);
    /// assert_eq!(app.database("notes.db").read::<(String,)>("SELECT text FROM notes"), [("Milk".to_string(),)]);
    ///
    /// // The same phone after the app was started again.
    /// let again = Headless::mount(Notes);
    /// again.use_database_of(&app);
    /// again.click("Add");
    /// assert_eq!(again.texts(), ["2 notes"]);
    ///
    /// again.fail_database("database or disk is full");
    /// again.click("Add");
    /// assert_eq!(again.dialogs(), ["Not saved: database or disk is full"]);
    /// ```
    ///
    /// It is the SQLite of your computer, which macOS has and most Linux systems do; there is none on
    /// Windows. A phone may have an older one.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    pub fn use_database(&self) {
        self.state.databases.replace(Some(Databases::default()));
        self.fire(|| {});
    }

    /// Like [`use_database`](Self::use_database), with the databases of another app: for what
    /// happens after a restart. Both use the same ones from then on.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    pub fn use_database_of(&self, other: &Headless) {
        let databases = other.state.databases.borrow_mut().get_or_insert_default().clone();
        self.state.databases.replace(Some(databases));
        self.fire(|| {});
    }

    /// Looks into a database of [`use_database`](Self::use_database), or prepares it.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    pub fn database(&self, file: &str) -> TestDatabase {
        TestDatabase { databases: self.databases(), name: (false, file.to_string()) }
    }

    /// Like [`database`](Self::database), for one of
    /// [`Database::encrypted`](crate::Database::encrypted).
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    pub fn encrypted_database(&self, file: &str) -> TestDatabase {
        TestDatabase { databases: self.databases(), name: (true, file.to_string()) }
    }

    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    fn databases(&self) -> Databases {
        self.state.databases.borrow_mut().get_or_insert_default().clone()
    }

    /// The next call of a database is an error, as when the disk is full.
    pub fn fail_database(&self, message: &str) {
        self.state.database_error.replace(Some(message.to_string()));
    }

    /// The oldest call of a database that waits, with what SQLite says to it.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    #[allow(clippy::type_complexity)]
    fn next_from_database(&self) -> Option<(Rc<dyn Fn(&str)>, uxv::Json<'static>)> {
        let databases = self.state.databases.borrow().clone()?;
        let call = {
            let mut open = self.state.native.borrow_mut();
            let is_one = |call: &NativeCall| match call.module {
                "Database" => call.function == "run",
                "EncryptedDatabase" => ["run", "isLost", "delete"].contains(&call.function),
                _ => false,
            };
            let index = open.iter().position(|(_, call)| is_one(call))?;
            open.remove(index).1
        };
        let name = (call.module != "Database", argument(&call, "file").as_text().unwrap_or_default().to_string());
        let answer = match (self.state.database_error.take(), call.function) {
            (Some(error), _) => Err(error),
            (None, "run") => {
                let steps = argument(&call, "steps");
                let steps: Vec<_> = steps.items().iter().map(crate::Sql::from_call).collect();
                run_in(&databases, &name, &steps)
            }
            .map(|rows| uxv::json!(rows.into_iter().map(|rows| rows.0).collect::<Vec<_>>())),
            (None, "delete") => {
                databases.borrow_mut().remove(&name);
                Ok(uxv::Json::Null)
            }
            (None, _) => Ok(false.into()),
        };
        let answer = match answer {
            Ok(value) => uxv::json!({ "Ok": value }),
            Err(error) => uxv::json!({ "Err": error }),
        };
        Some((call.reply, answer))
    }

    /// Lets the oldest open call of a function fail with `message`.
    pub fn fail_native(&self, function: &str, message: &str) -> bool {
        self.finish_native(function, &uxv::json!({ "Err": message }))
    }

    fn finish_native(&self, function: &str, answer: &uxv::Json<'_>) -> bool {
        let reply = {
            let mut open = self.state.native.borrow_mut();
            let Some(index) =
                open.iter().position(|(_, call)| format!("{}.{}", call.module, call.function) == function)
            else {
                return false;
            };
            if open[index].1.events { open[index].1.reply.clone() } else { open.remove(index).1.reply }
        };
        self.fire(|| reply(&answer.to_string()));
        true
    }

    /// Behaves like a platform that does not have this native module, to test
    /// what the app does without it.
    pub fn remove_module(&self, module: &str) {
        self.state.missing_modules.borrow_mut().push(module.to_string());
    }

    /// Changes the size of texts, as in the settings of the system: 2 is twice
    /// as large as usual.
    pub fn set_text_scale(&self, scale: f64) {
        self.fire(|| crate::window::set_text_scale(scale));
    }

    /// Asks for less motion, or no longer, as in the settings of the system: what
    /// [`reduced_motion`](crate::reduced_motion) returns.
    pub fn set_reduced_motion(&self, less: bool) {
        self.fire(|| crate::window::set_reduced_motion(less));
    }

    /// Sends the app to the background, or brings it back.
    pub fn set_active(&self, active: bool) {
        self.set_state(if active { AppState::Active } else { AppState::Background });
    }

    /// Sets what `app_state()` returns, such as covered by Control Center.
    pub fn set_state(&self, state: AppState) {
        self.fire(|| set_app_state(state));
    }

    /// Changes the size of the window, in points. An app starts with the size
    /// of a phone, 390 by 844.
    pub fn resize(&self, width: u32, height: u32) {
        self.fire(|| set_window_size(f64::from(width), f64::from(height)));
    }

    /// Closes the topmost sheet the way a user does. Returns `false` if there
    /// is none, or if it is [`modal`](crate::Sheet::modal).
    pub fn swipe_away_sheet(&self) -> bool {
        let top = self.state.sheets.borrow().last().map(|sheet| sheet.id);
        let mut closed = false;
        self.fire(|| closed = top.is_some_and(crate::sheets::close_by_user));
        closed
    }

    /// How many sheets are open.
    pub fn sheets(&self) -> usize {
        self.state.sheets.borrow().len()
    }

    /// Lets `milliseconds` pass: timers due by then fire, in order, including
    /// ones they start themselves.
    pub fn advance(&self, milliseconds: u32) {
        let mut left = milliseconds;
        loop {
            let next = self.state.timers.borrow().iter().map(|(delay, _)| *delay).filter(|delay| *delay <= left).min();
            let Some(next) = next else {
                for (delay, _) in self.state.timers.borrow_mut().iter_mut() {
                    *delay -= left;
                }
                self.state.clock.set(self.state.clock.get() + f64::from(left));
                self.fire(|| {});
                return;
            };
            self.state.clock.set(self.state.clock.get() + f64::from(next));
            let mut due = Vec::new();
            {
                let mut timers = self.state.timers.borrow_mut();
                let mut waiting = Vec::new();
                for (delay, run) in timers.drain(..) {
                    if delay == next { due.push(run) } else { waiting.push((delay - next, run)) }
                }
                *timers = waiting;
            }
            left -= next;
            for run in due {
                self.fire(run);
            }
        }
    }

    /// Sets the time of day, in milliseconds since 1970. `advance` moves it,
    /// and `Date::today()` follows. A test starts in 1970.
    pub fn set_time(&self, milliseconds: f64) {
        self.state.epoch.set(milliseconds - self.state.clock.get());
    }

    /// Sets what `locale()` returns for this app.
    pub fn set_locale(&self, locale: &str) {
        *self.state.locale.borrow_mut() = locale.to_string();
    }

    /// The texts the app has passed to `share`, oldest first.
    pub fn shared(&self) -> Vec<String> {
        self.state.shared.borrow().clone()
    }

    /// The badges of the tabs, in order; empty for a tab without one.
    pub fn tab_badges(&self) -> Vec<String> {
        let mut badges = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Tab { badge, .. } = node {
                badges.push(badge.as_ref().map(Bound::get).unwrap_or_default());
            }
        });
        badges
    }

    /// The path data of the icons on the visible screen, in order.
    pub fn icons(&self) -> Vec<String> {
        let mut paths = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Icon(path) = node {
                paths.push(path.clone());
            }
        });
        paths
    }

    /// Runs a handler the way a backend does: the app stays alive on a panic.
    /// Everything that happens to the app goes through here, so that what it starts gets its answers.
    fn fire(&self, handler: impl FnOnce()) {
        self.activate();
        guard(handler);
        // Code that another thread woke in the meantime.
        self.settle();
        #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
        while let Some((reply, answer)) = self.next_from_database() {
            guard(|| reply(&answer.to_string()));
            self.settle();
        }
    }

    fn settle(&self) {
        crate::tasks::run_ready();
        crate::returns::settle();
        crate::visits::settle();
    }

    /// The current content of every text on the visible screen, in order.
    /// A list contributes the texts of the rows it shows.
    pub fn texts(&self) -> Vec<String> {
        let mut texts = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Text(bound, _) = node {
                texts.push(bound.get());
            }
        });
        texts
    }

    /// How many times each text has been written, in order. A text that was
    /// only set at mount reports 1.
    pub fn text_writes(&self) -> Vec<usize> {
        let mut writes = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Text(bound, _) = node {
                writes.push(bound.writes.get());
            }
        });
        writes
    }

    /// How many times each `if`/`match`/`for` has replaced its children, in
    /// order, counting the first fill. Nested ones follow their parent.
    pub fn region_swaps(&self) -> Vec<usize> {
        let mut swaps = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Region(region) = node {
                swaps.push(region.borrow().swaps);
            }
        });
        swaps
    }

    /// The current label of every button, in order.
    pub fn buttons(&self) -> Vec<String> {
        let mut labels = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Button { label, .. } = node {
                labels.push(label.get());
            }
        });
        labels
    }

    /// Presses the first thing with this text or label: a button, or else a
    /// container with `on_click`, a `Checkbox`, a `Switch`, a part of `Segments` or of a
    /// `RadioGroup`, a tab or a row. Returns whether there was
    /// one that is not disabled.
    pub fn click(&self, label: &str) -> bool {
        self.click_button(label).unwrap_or_else(|| {
            if self.click_span(label) {
                return true;
            }
            let pick = |name: &str, data: &uxv::Json<'_>| {
                (name != "Select").then(|| crate::controls::picks(name, data, label)).flatten()
            };
            self.tap(label)
                || self.tick(label)
                || self.flip(label)
                || self.control(None, pick)
                || self.select_tab(label)
                || self.click_row(label)
        })
    }

    /// Taps the part of a text that is a link with these words.
    fn click_span(&self, words: &str) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            if let Mounted::Text(_, Some(spans)) = node
                && handler.is_none()
            {
                handler =
                    spans.current().into_iter().find(|span| span.text.trim() == words).and_then(|span| span.on_click);
            }
        });
        let Some(handler) = handler else { return false };
        self.fire(|| handler());
        true
    }

    /// The event of the first control for which `event` has one, sent to it.
    fn control(
        &self,
        wanted: Option<&str>,
        event: impl Fn(&str, &uxv::Json<'_>) -> Option<uxv::Json<'static>>,
    ) -> bool {
        let mut found = None;
        self.visit(&mut |node| {
            let named = wanted.map_or(Some(node), |wanted| node.named(wanted));
            if let Some(Mounted::Native { name, data: Some(data), on_event: Some(report) }) = named
                && found.is_none()
            {
                let data = crate::data::any(&data.get());
                found = event(name, &data).map(|event| (report.clone(), event.to_string()));
            }
        });
        let Some((report, event)) = found else {
            return false;
        };
        self.fire(|| report(&event));
        true
    }

    /// Flips a `Switch` with this label.
    fn flip(&self, label: &str) -> bool {
        let mut found = None;
        self.visit(&mut |node| {
            if let Some(Mounted::Switch(Some(value))) = node.named(label) {
                found.get_or_insert(*value);
            }
        });
        let Some(value) = found else { return false };
        self.fire(|| value.update(|on| *on = !*on));
        true
    }

    /// Ticks a `Checkbox` with this text.
    fn tick(&self, text: &str) -> bool {
        self.control(None, |name, data| {
            let is_it = name == "Checkbox" && data["title"] == text && data["disabled"] != true;
            is_it.then(|| uxv::json!({ "checked": data["checked"] != true }))
        })
    }

    /// Chooses the option with this text in the first `Select`, `Segments` or
    /// `RadioGroup` that has it, or an item of a `menu` or `context_menu`. Returns
    /// whether there was one that is not disabled.
    pub fn choose(&self, text: &str) -> bool {
        if self.control(None, |name, data| crate::controls::picks(name, data, text)) {
            return true;
        }
        let Some(run) = crate::menus::item(text) else {
            return false;
        };
        self.fire(|| run());
        true
    }

    /// Moves the `Slider` with this label and lets it go. Returns whether there is
    /// one that is not disabled.
    pub fn slide(&self, label: &str, value: f64) -> bool {
        self.control(Some(label), |name, data| {
            (name == "Slider" && data["disabled"] != true).then(|| uxv::json!({ "released": value }))
        })
    }

    /// `None` without a button of this name, `false` if it is disabled.
    fn click_button(&self, label: &str) -> Option<bool> {
        let mut handler = None;
        let mut found = false;
        let mut is_disabled = false;
        self.visit(&mut |node| {
            if let Mounted::Titled { header, .. } = node
                && !found
                && let Some(action) = header.actions().into_iter().find(|action| action.label == label)
            {
                found = true;
                handler = Some(action.on_click);
            }
            // By its `label` too, as on a screen: several buttons can have the same text.
            let named = node.named(label);
            if let Mounted::Button { label: bound, disabled, on_click } = named.unwrap_or(node)
                && !found
                && (named.is_some() || bound.get() == label)
            {
                if disabled.get() {
                    is_disabled = true;
                } else {
                    found = true;
                    handler = on_click.clone();
                }
            }
        });
        if let Some(handler) = handler {
            self.fire(|| handler());
        }
        (found || is_disabled).then_some(found)
    }

    /// Presses whatever has this text or label: a button, a container, a tab,
    /// a row, the button of a dialog.
    pub(crate) fn press(&self, name: &str) -> bool {
        let buttons = self.dialog_buttons();
        if !buttons.is_empty() {
            // It covers the rest.
            let position = buttons.iter().position(|button| button == name);
            return position.is_some_and(|position| self.answer_dialog(position + 1 == buttons.len()));
        }
        self.click(name)
    }

    /// Selects the first row that shows this text.
    fn click_row(&self, name: &str) -> bool {
        let mut row = None;
        self.visit(&mut |node| {
            if let Mounted::List { rows, on_select: Some(on_select), .. } = node
                && let Some((index, _)) =
                    rows.iter().find(|(_, content)| content.named(name).is_some() || content.shows(name))
            {
                row = Some((on_select.clone(), index.get_untracked()));
            }
        });
        let found = row.is_some();
        if let Some((on_select, index)) = row {
            self.fire(|| on_select(index));
        }
        found
    }

    /// What a user can read or hear on the screen.
    pub(crate) fn everything(&self) -> Vec<String> {
        let dialogs = self.dialogs().into_iter().chain(self.dialog_buttons());
        let bars = self.title().into_iter().chain(self.header_actions()).chain(self.tabs());
        let all = bars.chain(self.texts()).chain(self.buttons()).chain(self.labels()).chain(dialogs);
        all.filter(|text| !text.is_empty()).collect()
    }

    /// Whether the first button labelled `label` is disabled, or the first
    /// container with `on_click` that shows this text.
    pub fn is_disabled(&self, label: &str) -> Option<bool> {
        let mut result = None;
        self.visit(&mut |node| {
            if let Mounted::Button { label: bound, disabled, .. } = node
                && result.is_none()
                && bound.get() == label
            {
                result = Some(disabled.get());
            }
            let named = node.named(label);
            if let Mounted::Container { on_click: Some(_), disabled, .. } = named.unwrap_or(node)
                && result.is_none()
                && (named.is_some() || node.shows(label))
            {
                result = Some(disabled.as_ref().is_some_and(Bound::get));
            }
        });
        result
    }

    /// Taps the first tappable container that shows `text`.
    pub fn tap(&self, text: &str) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            let named = node.named(text);
            if let Mounted::Container { on_click: Some(on_click), disabled, .. } = named.unwrap_or(node)
                && !disabled.as_ref().is_some_and(Bound::get)
                && handler.is_none()
                && (named.is_some() || node.shows(text))
            {
                handler = Some(on_click.clone());
            }
        });
        match handler {
            Some(handler) => {
                self.fire(|| handler());
                true
            }
            None => false,
        }
    }

    /// The first `wanted` gesture of a container that shows `text` or has it as
    /// its label.
    fn gesture<T>(&self, text: &str, wanted: impl Fn(&Gestures) -> Option<T>) -> Option<T> {
        let mut found = None;
        self.visit(&mut |node| {
            let named = node.named(text);
            if let Mounted::Container { gestures, .. } = named.unwrap_or(node)
                && found.is_none()
                && (named.is_some() || node.shows(text))
            {
                found = wanted(gestures);
            }
        });
        found
    }

    /// Rests a finger on the container with `on_long_press` that shows `text`.
    pub fn long_press(&self, text: &str) -> bool {
        let handler = self.gesture(text, |gestures| gestures.on_long_press.clone());
        let found = handler.is_some();
        if let Some(handler) = handler {
            self.fire(|| handler());
        }
        found
    }

    /// Drags the container with `on_drag` that shows `text` this far, and
    /// lets go.
    pub fn drag(&self, text: &str, x: f64, y: f64) -> bool {
        let handler = self.gesture(text, |gestures| gestures.on_drag.clone());
        let found = handler.is_some();
        if let Some(handler) = handler {
            for done in [false, true] {
                self.fire(|| handler(Drag { x, y, done }));
            }
        }
        found
    }

    /// Moves two fingers on the container with `on_pinch` that shows `text`,
    /// until they are `scale` times as far apart, and lets go.
    pub fn pinch(&self, text: &str, scale: f64) -> bool {
        let handler = self.gesture(text, |gestures| gestures.on_pinch.clone());
        let found = handler.is_some();
        if let Some(handler) = handler {
            for done in [false, true] {
                self.fire(|| handler(Pinch { scale, done }));
            }
        }
        found
    }

    /// Drags a row of the first `List` with `on_move` to another place.
    pub fn move_row(&self, from: usize, to: usize) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            if let Mounted::List { count, gestures, .. } = node
                && handler.is_none()
                && from.max(to) < count.get()
            {
                handler.clone_from(&gestures.on_move);
            }
        });
        let found = handler.is_some();
        if let Some(handler) = handler {
            self.fire(|| handler(from, to));
        }
        found
    }

    /// Swipes a row of the first `List` with `on_swipe` away.
    pub fn swipe_row(&self, index: usize) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            if let Mounted::List { count, gestures, .. } = node
                && handler.is_none()
                && index < count.get()
            {
                handler.clone_from(&gestures.on_swipe);
            }
        });
        let found = handler.is_some();
        if let Some(handler) = handler {
            self.fire(|| handler(index));
        }
        found
    }

    fn refresh(&self) -> Option<Wheel> {
        let mut found = None;
        self.visit(&mut |node| {
            if let Mounted::List { gestures, .. } | Mounted::Container { gestures, .. } = node
                && found.is_none()
            {
                found.clone_from(&gestures.refresh);
            }
        });
        found
    }

    /// Pulls down the first element with `on_refresh`.
    pub fn pull_to_refresh(&self) -> bool {
        let refresh = self.refresh();
        if let Some((pull, _)) = &refresh {
            self.fire(|| pull());
        }
        refresh.is_some()
    }

    /// Whether the wheel of an element with `on_refresh` turns.
    pub fn is_refreshing(&self) -> bool {
        self.refresh().is_some_and(|(_, turning)| turning.get())
    }

    /// What the `Canvas` with this label draws; empty without one. It is as
    /// wide as the window unless it has a `width`.
    pub fn shapes(&self, label: &str) -> Vec<Shape> {
        let mut found = Vec::new();
        self.visit(&mut |node| {
            if let Some(Mounted::Canvas { shapes, .. }) = node.named(label) {
                found.clone_from(&shapes.borrow());
            }
        });
        found
    }

    /// Rests a finger on the `Canvas` with this label, or lifts it with
    /// `None`.
    pub fn hold(&self, label: &str, place: Option<(f64, f64)>) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            if let Some(Mounted::Canvas { on_hold: Some(on_hold), .. }) = node.named(label) {
                handler = Some(on_hold.clone());
            }
        });
        let found = handler.is_some();
        if let Some(handler) = handler {
            self.fire(|| handler(place.map(Point::from)));
        }
        found
    }

    /// What screen readers say for the elements that have a `label`.
    pub fn labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Named { label: Some(label), .. } = node {
                labels.push(label.get());
            }
        });
        labels
    }

    /// Buttons and text fields that a screen reader cannot name, each by what
    /// is known about it. Compare it with an empty list for every screen.
    pub fn unnamed_controls(&self) -> Vec<String> {
        let mut unnamed = Vec::new();
        let mut named = Vec::new();
        self.visit(&mut |node| {
            // The element in it comes right after its name.
            if let Mounted::Named { label: Some(_), node, .. } = node {
                named.push(std::ptr::from_ref::<Mounted>(node));
            }
            if named.contains(&std::ptr::from_ref(node)) {
                return;
            }
            match node {
                Mounted::Container { on_click: Some(_), .. } if !node.says_something() => {
                    let mut inside = Vec::new();
                    node.visit(&mut |node| match node {
                        Mounted::Icon(path) => inside.push(format!("Icon {path}")),
                        Mounted::Image { source, .. } => inside.push(format!("Image {}", source.get())),
                        _ => {}
                    });
                    unnamed.push(format!(
                        "button with {}",
                        if inside.is_empty() { "nothing".into() } else { inside.join(", ") }
                    ));
                }
                Mounted::Button { label, .. } if label.get().is_empty() => unnamed.push("Button without a text".into()),
                Mounted::Input { placeholder, .. } if placeholder.is_empty() => unnamed.push("TextInput".into()),
                _ => {}
            }
        });
        unnamed
    }

    /// Whether the element with this label or text is `selected`; `None` if
    /// it does not say.
    pub fn is_selected(&self, text: &str) -> Option<bool> {
        let mut result = None;
        self.visit(&mut |node| {
            if let Mounted::Named { selected: Some(selected), node: inner, .. } = node
                && result.is_none()
                && (node.named(text).is_some() || inner.shows(text))
            {
                result = Some(selected.get());
            }
        });
        result
    }

    /// Types `text` into the field with this placeholder or label, replacing its content.
    pub fn type_text(&self, placeholder: &str, text: &str) -> bool {
        let mut field = None;
        self.visit(&mut |node| {
            let named = node.named(placeholder);
            if let Mounted::Input { placeholder: own, value, focus, .. } = named.unwrap_or(node)
                && field.is_none()
                && (named.is_some() || own == placeholder)
            {
                field = Some((*value, focus.clone()));
            }
        });
        match field {
            Some((value, focus)) => {
                self.fire(|| move_focus(Some(&focus)));
                if let Some(value) = value {
                    self.fire(|| value.set(text.to_string()));
                }
                true
            }
            None => false,
        }
    }

    /// Presses return in the field with this placeholder or label.
    pub fn submit(&self, placeholder: &str) -> bool {
        let mut handler = None;
        let mut found = false;
        self.visit(&mut |node| {
            let named = node.named(placeholder);
            if let Mounted::Input { placeholder: own, on_submit, .. } = named.unwrap_or(node)
                && !found
                && (named.is_some() || own == placeholder)
            {
                found = true;
                handler = on_submit.clone();
            }
        });
        // A phone closes the keyboard, and the handler may open it again.
        if found {
            self.fire(|| move_focus(None));
        }
        if let Some(handler) = handler {
            self.fire(|| handler());
        }
        found
    }

    /// Presses a key of a real keyboard, for [`on_key`](crate::on_key) and
    /// [`shortcut`](crate::shortcut): `a`, `Enter`, `Ctrl+S`. A field that has the
    /// focus keeps letters to itself, but use `type_text` to write in it. Returns whether
    /// the app used the key.
    ///
    /// # Panics
    ///
    /// If there is no such key.
    pub fn press_key(&self, keys: &str) -> bool {
        let (in_field, used) = (self.focused().is_some(), Cell::new(false));
        self.fire(|| used.set(crate::keys::press(keys, in_field)));
        used.get()
    }

    /// The placeholder, or without one the label, of the text field that has
    /// the focus.
    pub fn focused(&self) -> Option<String> {
        let mut focused = None;
        self.visit(&mut |node| {
            if let Mounted::Input { focus, .. } = node
                && focus.has_it.get()
            {
                focused = Some(focus.name.clone());
            }
        });
        focused
    }

    /// Where the elements with a `scroll_handle` were last asked to go.
    pub fn scrolled_to(&self) -> Vec<ScrollTo> {
        let mut places = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::List { gestures, .. } | Mounted::Container { gestures, .. } = node {
                places.extend(gestures.scrolled.get());
            }
        });
        places
    }

    /// Flips the `index`-th switch on the visible screen.
    pub fn toggle(&self, index: usize) -> bool {
        let mut switches = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Switch(value) = node {
                switches.push(*value);
            }
        });
        match switches.get(index) {
            Some(value) => {
                if let Some(value) = value {
                    self.fire(|| value.update(|on| *on = !*on));
                }
                true
            }
            None => false,
        }
    }

    /// The sources of the images on the visible screen, in order.
    pub fn images(&self) -> Vec<String> {
        let mut sources = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Image { source, .. } = node {
                sources.push(source.get());
            }
        });
        sources
    }

    /// The row counts of the lists on the visible screen, in order.
    pub fn list_counts(&self) -> Vec<usize> {
        let mut counts = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::List { count, .. } = node {
                counts.push(count.get());
            }
        });
        counts
    }

    /// Scrolls the first list so that `first` is its top row. The same rows
    /// are reused: only their index signals change.
    pub fn scroll_list_to(&self, first: usize) {
        let mut targets = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::List { rows, .. } = node
                && targets.is_empty()
            {
                targets = rows.iter().map(|(index, _)| *index).collect();
            }
        });
        self.fire(|| {
            for (offset, index) in targets.into_iter().enumerate() {
                index.set(first + offset);
            }
        });
    }

    /// Taps the row with this index in the first list.
    pub fn select_row(&self, index: usize) -> bool {
        let mut handler = None;
        self.visit(&mut |node| {
            if let Mounted::List { on_select, .. } = node
                && handler.is_none()
            {
                handler = on_select.clone();
            }
        });
        match handler {
            Some(handler) => {
                self.fire(|| handler(index));
                true
            }
            None => false,
        }
    }

    /// Taps a tab in the bar. Returns whether there is one with this title.
    pub fn select_tab(&self, title: &str) -> bool {
        let mut found = None;
        self.visit(&mut |node| {
            if let Mounted::Tabs { selected, children } = node {
                let named = |tab: &Mounted| matches!(tab, Mounted::Tab { title: own, .. } if own == title);
                found = children.iter().position(named).map(|position| (*selected, position)).or(found);
            }
        });
        if let Some((selected, position)) = found {
            self.fire(|| selected.set(position));
        }
        found.is_some()
    }

    /// The titles of the tabs, in order.
    pub fn tabs(&self) -> Vec<String> {
        let mut titles = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Tab { title, .. } = node {
                titles.push(title.clone());
            }
        });
        titles
    }

    /// The titles of the screens pushed on top of the root, oldest first.
    pub fn pushed_titles(&self) -> Vec<String> {
        let pile = self.state.pile();
        let screens = pile.screens.borrow();
        screens.iter().skip(pile.base()).filter_map(|screen| screen.header).map(|header| header.title()).collect()
    }

    /// The title bar of the visible screen; `None` for a sheet and outside a
    /// `Stack`.
    fn header(&self) -> Option<Header> {
        let mut found = None;
        self.visit(&mut |node| {
            if let Mounted::Titled { header, .. } = node {
                // The pushed screens come after the first one of their stack.
                found = Some(*header);
            }
        });
        found
    }

    /// The title of the visible screen.
    pub fn title(&self) -> Option<String> {
        self.header().map(|header| header.title())
    }

    /// The labels of the buttons in the title bar. `click` presses them.
    pub fn header_actions(&self) -> Vec<String> {
        let actions = self.header().map(|header| header.actions()).unwrap_or_default();
        actions.into_iter().map(|action| action.label).collect()
    }

    /// Presses the back button. Returns whether there was a screen to leave.
    pub fn back(&self) -> bool {
        let mut is_back = false;
        self.fire(|| is_back = self.state.pile().pop());
        is_back
    }

    /// The addresses of the HTTP requests that are waiting for an answer.
    pub fn pending_requests(&self) -> Vec<String> {
        self.state.requests.borrow().iter().map(|(request, _)| request.url.clone()).collect()
    }

    /// Answers the oldest waiting request for `url`. Returns whether there was one.
    pub fn respond(&self, url: &str, result: Result<(u16, &str), &str>) -> bool {
        let answer = result.map(|(status, body)| Response::new(status).with_body(body)).map_err(str::to_string);
        self.answer_request(url, answer) || self.respond_to_transfer(url, result)
    }

    /// Lets a [`Service`](crate::rpc::Service), from `api::router(…)`, answer every waiting request, and those
    /// that follow from the answers. Returns how many there were. The streams of
    /// [`subscription`](crate::rpc::subscription()) get what the server has sent until now.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
    pub fn answer_from(&self, service: &crate::rpc::Service) -> usize {
        let mut answered = 0;
        // Enough for any app that comes to an end.
        while answered < 1000 {
            let next = self.state.requests.borrow().first().map(|(request, _)| request.clone());
            let Some(request) = next else {
                if self.run_streams(service) {
                    continue;
                }
                break;
            };
            let url = request.url.clone();
            let response = wait_for(service.answer(request));
            self.answer_request(&url, Ok(response));
            answered += 1;
        }
        answered
    }

    /// Connects streams that wait for it, and hands over what has been sent. Returns
    /// whether there was anything.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
    fn run_streams(&self, service: &crate::rpc::Service) -> bool {
        let is_stream = |call: &NativeCall| (call.module, call.function) == ("Streams", "open");
        let open: Vec<_> = {
            let native = self.state.native.borrow();
            let open = native.iter().filter(|(_, call)| is_stream(call));
            open.map(|(id, call)| {
                (*id, ["url", "headers", "body"].map(|name| argument(call, name)), call.reply.clone())
            })
            .collect()
        };
        self.state.streams.borrow_mut().retain(|id, _| open.iter().any(|(own, ..)| own == id));
        let mut has_told = false;
        for (id, [url, headers, body], reply) in open {
            let mut events = Vec::new();
            if !self.state.streams.borrow().contains_key(&id) {
                let mut request = Request::post(url.as_text().unwrap_or_default());
                request.body = body.as_text().map(Into::into);
                request.headers = crate::data::told_value(headers).unwrap_or_default();
                let crate::rpc::Reply { response, stream } = wait_for(service.reply(request));
                events.push(crate::streams::as_event(&response, stream.is_some()));
                if let Some(stream) = stream {
                    self.state.streams.borrow_mut().insert(id, stream);
                }
            }
            if let Some(stream) = self.state.streams.borrow_mut().get_mut(&id) {
                let mut context = std::task::Context::from_waker(std::task::Waker::noop());
                while let std::task::Poll::Ready(part) = stream.poll_next(&mut context) {
                    let Some(part) = part else {
                        events.push(uxv::json!({ "closed": "ended by the server" }));
                        break;
                    };
                    events.push(uxv::json!({ "text": String::from_utf8_lossy(&part).into_owned() }));
                }
            }
            for event in events {
                has_told = true;
                self.fire(|| reply(&uxv::json!({ "Ok": event }).to_string()));
            }
        }
        has_told
    }

    /// Cuts the connection of a stream. The app connects again after a while, see
    /// [`Headless::advance`], and gets what it has missed from the next
    /// [`answer_from`](Headless::answer_from).
    pub fn stream_lose(&self, url: &str) -> bool {
        self.send_event("Streams", url, |_| uxv::json!({ "closed": "lost" }))
    }

    /// Like [`respond`](Headless::respond), with headers:
    /// `app.respond_with(url, Response::new(429).with_header("Retry-After", "120"))`.
    pub fn respond_with(&self, url: &str, response: Response) -> bool {
        self.answer_request(url, Ok(response))
    }

    fn answer_request(&self, url: &str, answer: Result<Response, String>) -> bool {
        let position = self.state.requests.borrow().iter().position(|(own, _)| own.url == url);
        let Some(position) = position else {
            return false;
        };
        let (_, done) = self.state.requests.borrow_mut().remove(position);
        self.fire(|| done(answer));
        true
    }

    /// Ends the oldest upload or download of `url`. A downloaded file has the
    /// size of the text, but does not exist.
    fn respond_to_transfer(&self, url: &str, result: Result<(u16, &str), &str>) -> bool {
        let event = |call: &NativeCall| match result {
            Err(error) => uxv::json!({ "error": error }),
            Ok((status, body)) if call.function == "download" && (200..300).contains(&status) => {
                let name = argument(call, "name");
                let url = format!("file:///downloads/{}", name.as_text().unwrap_or_default());
                uxv::json!({ "file": { "url": url, "name": name, "mime": "", "size": body.len() } })
            }
            Ok((status, body)) => uxv::json!({ "status": status, "body": body }),
        };
        self.send_event("Transfers", url, event)
    }

    /// Says how much of an upload or a download of `url` is done.
    pub fn progress(&self, url: &str, bytes: u64, total: Option<u64>) -> bool {
        self.send_event("Transfers", url, |_| uxv::json!({ "bytes": bytes, "total": total }))
    }

    /// Lets the server of a [`crate::socket`] accept the connection.
    pub fn socket_open(&self, url: &str) -> bool {
        self.send_event("Sockets", url, |_| uxv::json!({ "open": true }))
    }

    /// Sends a message to the app through a socket.
    pub fn socket_receive(&self, url: &str, text: &str) -> bool {
        self.send_event("Sockets", url, |_| uxv::json!({ "text": text }))
    }

    /// Sends a binary message to the app through a socket.
    pub fn socket_receive_bytes(&self, url: &str, bytes: &[u8]) -> bool {
        self.send_event("Sockets", url, |_| uxv::json!({ "bytes": crate::Bytes::from(bytes) }))
    }

    /// Cuts the connection of a socket. The app connects again after a while,
    /// see [`Headless::advance`].
    pub fn socket_lose(&self, url: &str) -> bool {
        self.send_event("Sockets", url, |_| uxv::json!({ "closed": "lost" }))
    }

    /// The texts that the app has sent through its sockets to `url`, oldest first.
    pub fn socket_sent(&self, url: &str) -> Vec<String> {
        self.sent("Sockets.send(", url, "text")
    }

    /// The binary messages that the app has sent through its sockets to `url`.
    pub fn socket_sent_bytes(&self, url: &str) -> Vec<Vec<u8>> {
        self.sent::<crate::Bytes>("Sockets.sendBytes(", url, "bytes").into_iter().map(Vec::from).collect()
    }

    /// One argument of the calls of a function for the sockets to `url`.
    fn sent<T: uxv::Uxv>(&self, function: &'static str, url: &str, argument: &str) -> Vec<T> {
        let log = self.state.native_log.borrow();
        let calls = |function: &'static str| {
            log.iter().filter_map(move |line| {
                let arguments = line.strip_prefix(function)?.strip_suffix(')')?;
                crate::data::told::<uxv::Json<'static>>(arguments).ok()
            })
        };
        let ids: Vec<_> =
            calls("Sockets.connect(").filter(|call| call["url"] == url).map(|call| call["id"].clone()).collect();
        calls(function)
            .filter(|call| ids.contains(&call["id"]))
            .filter_map(|call| crate::data::told_value(call[argument].clone()).ok())
            .collect()
    }

    /// Sends one value to the oldest open call of a module that has this `url`.
    fn send_event(&self, module: &str, url: &str, event: impl Fn(&NativeCall) -> uxv::Json<'static>) -> bool {
        let found = self.state.native.borrow().iter().find_map(|(_, call)| {
            (call.module == module && call.events && argument(call, "url") == url)
                .then(|| (call.reply.clone(), uxv::json!({ "Ok": event(call) }).to_string()))
        });
        let Some((reply, answer)) = found else {
            return false;
        };
        self.fire(|| reply(&answer));
        true
    }

    /// Every HTTP request the app has made, oldest first.
    pub fn sent_requests(&self) -> Vec<Request> {
        self.state.sent.borrow().clone()
    }

    /// The dialogs on screen, oldest first, as `"title: message"`.
    pub fn dialogs(&self) -> Vec<String> {
        self.state.dialogs.borrow().iter().map(|(dialog, _)| format!("{}: {}", dialog.title, dialog.message)).collect()
    }

    /// The buttons of the oldest dialog: the one that confirms comes last.
    pub fn dialog_buttons(&self) -> Vec<String> {
        let dialogs = self.state.dialogs.borrow();
        let Some((dialog, confirmed)) = dialogs.first() else {
            return Vec::new();
        };
        let action = dialog.action.clone().unwrap_or_else(|| words().ok);
        let cancel = dialog.cancel.clone().unwrap_or_else(|| words().cancel);
        if confirmed.is_some() { vec![cancel, action] } else { vec![action] }
    }

    /// Closes the oldest dialog, confirming it or not. Returns whether there was one.
    pub fn answer_dialog(&self, confirm: bool) -> bool {
        if self.state.dialogs.borrow().is_empty() {
            return false;
        }
        let (_, confirmed) = self.state.dialogs.borrow_mut().remove(0);
        match confirmed {
            Some(confirmed) if confirm => self.fire(confirmed),
            // Code that awaits the answer goes on without one.
            closed => {
                self.activate();
                drop(closed);
                crate::tasks::wake_let_down();
            }
        }
        true
    }

    /// What `storage::get(key)` returns for this app.
    pub fn stored(&self, key: &str) -> Option<String> {
        self.state.storage_get(key)
    }

    /// The addresses passed to `open_url`, oldest first.
    pub fn opened_urls(&self) -> Vec<String> {
        self.state.opened.borrow().clone()
    }

    /// What the app last copied to the clipboard.
    pub fn clipboard(&self) -> Option<String> {
        self.state.clipboard.borrow().clone()
    }

    /// The title from [`window_title`](crate::window_title), if there is one.
    pub fn window_title(&self) -> Option<String> {
        self.state.window_title.borrow().clone()
    }

    /// The user closes the window: whether [`before_close`](crate::before_close) lets it go.
    pub fn try_to_close(&self) -> bool {
        crate::may_close()
    }

    /// How many haptic taps the app has asked for.
    pub fn haptics(&self) -> usize {
        self.state.haptics.get()
    }

    /// The names of the custom native elements on the visible screen, in order.
    pub fn natives(&self) -> Vec<String> {
        let mut names = Vec::new();
        self.visit(&mut |node| {
            if let Mounted::Native { name, .. } = node {
                names.push(name.clone());
            }
        });
        names
    }

    /// The `data` of the first custom native element with this name.
    pub fn native_data(&self, name: &str) -> Option<uxv::Json<'static>> {
        let mut found = None;
        self.visit(&mut |node| {
            if let Mounted::Native { name: own, data: Some(data), .. } = node
                && found.is_none()
                && own == name
            {
                found = crate::data::told(&data.get()).ok();
            }
        });
        found
    }

    /// Reports something the way the first custom native element with this name
    /// does. Returns whether there is one with `on_event`.
    pub fn native_event(&self, name: &str, event: impl uxv::ToJson) -> bool {
        let mut found = None;
        self.visit(&mut |node| {
            if let Mounted::Native { name: own, on_event: Some(report), .. } = node
                && found.is_none()
                && own == name
            {
                found = Some(report.clone());
            }
        });
        let Some(report) = found else {
            return false;
        };
        let event = crate::data::text_of(&event);
        self.fire(|| report(&event));
        true
    }

    /// Sends a text from the page in the first `WebView`, as `uxide.post` does.
    pub fn web_message(&self, text: &str) -> bool {
        self.native_event(crate::web_view::NAME, uxv::json!({ "message": text }))
    }

    /// Lets the page in the first `WebView` go to an address. Returns what its
    /// `on_navigate` decided, and `None` without a `WebView`.
    pub fn web_navigate(&self, url: &str) -> Option<bool> {
        let event = uxv::json!({ "navigate": { "id": 0, "url": url } });
        let asked = self.native_event(crate::web_view::NAME, event);
        let answer = self.state.native_log.borrow().last().cloned().unwrap_or_default();
        asked.then(|| !answer.contains("\"go\":false"))
    }

    /// The messages of the panics the app survived, oldest first.
    pub fn errors(&self) -> Vec<String> {
        self.state.errors.borrow().clone()
    }
}

impl Mounted {
    fn visit(&self, visitor: &mut dyn FnMut(&Mounted)) {
        visitor(self);
        match self {
            Mounted::Container { children, .. } => {
                children.iter().for_each(|child| child.visit(visitor));
            }
            Mounted::Region(region) => {
                region.borrow().children.iter().for_each(|child| child.visit(visitor));
            }
            Mounted::Rows(rows) => rows.borrow().iter().for_each(|row| row.visit(visitor)),
            Mounted::List { count, rows, .. } => {
                // Only rows that currently show an existing item are visible.
                for (index, row) in rows {
                    if index.get_untracked() < count.get() {
                        row.visit(visitor);
                    }
                }
            }
            Mounted::Titled { content, pile, .. } => {
                let screens = pile.as_ref().map(|pile| pile.screens.borrow());
                match screens.as_ref().and_then(|screens| screens.last()) {
                    Some(top) => top.content.visit(visitor),
                    None => content.visit(visitor),
                }
            }
            Mounted::Tabs { selected, children } => {
                let selected = selected.get_untracked();
                for (position, tab) in children.iter().enumerate() {
                    // The bar shows the title and badge of every tab.
                    visitor(tab);
                    if let Mounted::Tab { content, .. } = tab
                        && position == selected
                    {
                        content.visit(visitor);
                    }
                }
            }
            Mounted::Tab { content, .. } => content.visit(visitor),
            Mounted::Named { node, .. } => node.visit(visitor),
            Mounted::Text(_, _)
            | Mounted::Button { .. }
            | Mounted::Input { .. }
            | Mounted::Switch(_)
            | Mounted::Image { .. }
            | Mounted::Icon(_)
            | Mounted::Canvas { .. }
            | Mounted::Native { .. }
            | Mounted::Other => {}
        }
    }

    /// The element, if this is one with this label.
    fn named(&self, wanted: &str) -> Option<&Mounted> {
        match self {
            Mounted::Named { label: Some(label), node, .. } if label.get() == wanted => Some(node),
            _ => None,
        }
    }

    /// Whether there is a text, a label or a described picture in it.
    fn says_something(&self) -> bool {
        let mut found = false;
        self.visit(&mut |node| {
            found |= match node {
                Mounted::Text(text, _) => !text.get().is_empty(),
                Mounted::Button { label, .. } => !label.get().is_empty(),
                Mounted::Image { alt, .. } => !alt.is_empty(),
                Mounted::Named { label, .. } => label.is_some(),
                _ => false,
            };
        });
        found
    }

    fn shows(&self, text: &str) -> bool {
        let mut found = false;
        self.visit(&mut |node| {
            if let Mounted::Text(bound, _) = node {
                found |= bound.get() == text;
            }
        });
        found
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
fn run_in(databases: &Databases, name: &(bool, String), steps: &[crate::Sql]) -> Result<Vec<crate::Rows>, String> {
    let mut open = databases.borrow_mut();
    if !open.contains_key(name) {
        open.insert(name.clone(), crate::database::sqlite::Connection::open(":memory:")?);
    }
    open[name].run(steps)
}

/// A database of [`Headless::use_database`], for the test itself.
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
pub struct TestDatabase {
    databases: Databases,
    name: (bool, String),
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
impl TestDatabase {
    /// Runs a statement, such as one that fills a table before the app is used.
    ///
    /// # Panics
    ///
    /// If SQLite refuses it.
    #[track_caller]
    pub fn run(&self, sql: impl Into<crate::Sql>) -> crate::Rows {
        match run_in(&self.databases, &self.name, &[sql.into()]) {
            Ok(mut answers) => answers.pop().unwrap_or_default(),
            Err(error) => panic!("{}: {error}", self.name.1),
        }
    }

    /// The rows of a statement, as tuples or structs like those of
    /// [`Rows::read`](crate::Rows::read).
    ///
    /// # Panics
    ///
    /// If SQLite refuses it, or the columns are of other types.
    #[track_caller]
    pub fn read<T: uxv::Uxv>(&self, sql: impl Into<crate::Sql>) -> Vec<T> {
        match self.run(sql).read() {
            Ok(rows) => rows,
            Err(error) => panic!("{}: {error}", self.name.1),
        }
    }
}

fn argument(call: &NativeCall, name: &str) -> uxv::Json<'static> {
    crate::data::told::<uxv::Json<'static>>(&call.arguments)
        .map(|arguments| arguments[name].clone())
        .unwrap_or_default()
}

fn container(
    children: &[Node],
    on_click: &Option<Rc<dyn Fn()>>,
    disabled: &Option<Prop<bool>>,
    gestures: Gestures,
) -> Mounted {
    Mounted::Container {
        children: children.iter().map(mount).collect(),
        on_click: on_click.clone(),
        disabled: disabled.as_ref().map(Bound::new),
        gestures,
    }
}

macro_rules! container_of {
    ($element:expr) => {
        container(
            &$element.children,
            &$element.on_click,
            &$element.disabled,
            Gestures {
                on_long_press: $element.on_long_press.clone(),
                on_drag: $element.on_drag.clone(),
                on_pinch: $element.on_pinch.clone(),
                on_swipe: None,
                on_move: None,
                refresh: Gestures::refresh(&$element.refresh),
                scrolled: Gestures::scrolled(&$element.scrolling),
            },
        )
    };
}

fn mount(node: &Node) -> Mounted {
    let _inside = crate::inspect::enter(node);
    let mounted = mount_element(node);
    match node.frame() {
        Some(frame) if frame.label.is_some() || frame.selected.is_some() => Mounted::Named {
            label: frame.label.as_ref().map(Bound::new),
            selected: frame.selected.as_ref().map(Bound::new),
            node: Box::new(mounted),
        },
        _ => mounted,
    }
}

fn mount_element(node: &Node) -> Mounted {
    match node {
        Node::View(view) => container_of!(view),
        Node::Row(view) => container_of!(view),
        Node::ScrollView(view) => container_of!(view),
        Node::Fragment(children) => container(children, &None, &None, Gestures::default()),
        Node::Stack(stack) => Mounted::Titled {
            header: stack.header,
            content: Box::new(container(&stack.children, &None, &None, Gestures::default())),
            pile: Some(Pile::default()),
        },
        Node::Tabs(tabs) => Mounted::Tabs {
            selected: tabs.selected.unwrap_or_else(|| signal(0)),
            children: tabs.children.iter().map(mount).collect(),
        },
        Node::Tab(tab) => Mounted::Tab {
            title: tab.title.clone(),
            badge: tab.badge.as_ref().map(Bound::new),
            content: Box::new(container(&tab.children, &None, &None, Gestures::default())),
        },
        Node::Icon(icon) => Mounted::Icon(icon.path.clone()),
        Node::Canvas(canvas) => {
            let window = crate::window_size();
            let size = signal(Size {
                width: canvas.frame.width.as_ref().map_or(window.width, Prop::current),
                height: canvas.frame.height.as_ref().map_or(window.height, Prop::current),
            });
            let shapes = Rc::new(RefCell::new(Vec::new()));
            let target = shapes.clone();
            canvas.bind(size, move |shapes| {
                target.replace(shapes);
            });
            Mounted::Canvas { shapes, on_hold: canvas.on_hold.clone() }
        }
        Node::Text(text) => Mounted::Text(Bound::new(&text.content), text.spans.clone()),
        Node::Button(button) => Mounted::Button {
            label: Bound::new(&button.label),
            disabled: Bound::new(&button.disabled),
            on_click: button.on_click.clone(),
        },
        Node::TextInput(input) => {
            let label = input.frame.label.as_ref().map(Prop::current).unwrap_or_default();
            let focus = Rc::new(FieldFocus {
                name: if input.placeholder.is_empty() { label } else { input.placeholder.clone() },
                has_it: Cell::new(false),
                changed: Box::new(input.focus_changed()),
            });
            if let Some(handle) = input.focus {
                let field = Rc::downgrade(&focus);
                handle.bind(move |take| {
                    if let Some(field) = field.upgrade()
                        && (take || field.has_it.get())
                    {
                        move_focus(take.then_some(&field));
                    }
                });
            }
            if input.autofocus {
                move_focus(Some(&focus));
            }
            Mounted::Input {
                placeholder: input.placeholder.clone(),
                value: input.value,
                on_submit: input.on_submit.clone(),
                focus,
            }
        }
        Node::Switch(switch) => Mounted::Switch(switch.value),
        Node::Layers(layers) => container_of!(layers),
        Node::Keyed(keyed) => {
            let rows = Rc::new(RefCell::new(KeyedRows::default()));
            let (target, keyed) = (rows.clone(), keyed.clone());
            effect(move || {
                let mut shown = target.take();
                keyed.update(&mut shown, mount, |_| {}, |_, _| {});
                target.replace(shown);
            });
            Mounted::Rows(rows)
        }
        Node::Image(image) => Mounted::Image { source: Bound::new(&image.source), alt: image.alt.clone() },
        Node::Spinner(_) => Mounted::Other,
        Node::Native(native) => Mounted::Native {
            name: native.name.clone(),
            data: native.data.as_ref().map(Bound::new),
            on_event: native.on_event.clone(),
        },
        Node::List(list) => {
            let rows = (0..VISIBLE_ROWS)
                .map(|position| {
                    let index = signal(position);
                    let row = list.row.as_ref().map_or(Mounted::Other, |row| mount(&row(index)));
                    (index, row)
                })
                .collect();
            let gestures = Gestures {
                on_swipe: list.on_swipe.as_ref().map(|(_, handler)| handler.clone()),
                on_move: list.on_move.clone(),
                refresh: Gestures::refresh(&list.refresh),
                scrolled: Gestures::scrolled(&list.scrolling),
                ..Gestures::default()
            };
            Mounted::List { count: Bound::new(&list.count), rows, on_select: list.on_select.clone(), gestures }
        }
        Node::Dynamic(dynamic) => {
            let region = Rc::new(RefCell::new(Region::default()));
            let (target, dynamic) = (region.clone(), dynamic.clone());
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                // Stop the old children's effects before building new ones.
                let old = std::mem::take(&mut *target.borrow_mut());
                let swaps = old.swaps + 1;
                drop(old);
                let (children, scope) = Scope::run(|| nodes.iter().map(mount).collect());
                *target.borrow_mut() = Region { children, _scope: Some((scope, state)), swaps };
            });
            Mounted::Region(region)
        }
    }
}
