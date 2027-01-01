//! What the framework needs from the platform it runs on, and the functions
//! an app calls to use it: navigation, network, storage.
//!
//! Each backend (iOS, Android, web, the headless one for tests) implements
//! [`Platform`] and installs it when it mounts the app.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Once;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::context::Context;
use crate::module::{Cancel, NativeCall};
use crate::patches::inside::News;
use crate::reactive::{Signal, effect, reset_observer, signal};
use crate::router::{self, Kind, Place};
use crate::sheets::Sheet;
use crate::view::{IntoView, Node};

/// The answer to an HTTP request.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// As the server sent them. In a browser only those it lets a page see,
    /// with `Access-Control-Expose-Headers`.
    pub headers: Vec<(String, String)>,
}

impl Response {
    /// An answer for a test; see [`Headless::respond_with`](crate::headless::Headless::respond_with).
    pub fn new(status: u16) -> Self {
        Response { status, body: Vec::new(), headers: Vec::new() }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn with_body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// The value of a header, such as `Retry-After`, in any spelling.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|error| format!("Unexpected answer: {error}"))
    }
}

/// An HTTP request. Build one with [`Request::get`] or [`Request::post`].
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

impl Request {
    /// For methods without a function of their own: `Request::new("PATCH", url)`.
    pub fn new(method: &str, url: impl Into<String>) -> Self {
        Request { method: method.to_string(), url: url.into(), headers: Vec::new(), body: None }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Request::new("GET", url)
    }

    pub fn post(url: impl Into<String>) -> Self {
        Request::new("POST", url)
    }

    pub fn put(url: impl Into<String>) -> Self {
        Request::new("PUT", url)
    }

    pub fn delete(url: impl Into<String>) -> Self {
        Request::new("DELETE", url)
    }

    /// Adds a header, such as `("Authorization", "Bearer ...")`.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// The value of a header, in any spelling. For a middleware of a server.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// The token in the header `Authorization: Bearer …`, for the middleware of a
    /// server that looks for the session.
    pub fn bearer(&self) -> Option<&str> {
        let (kind, token) = self.header_value("Authorization")?.split_once(' ')?;
        kind.eq_ignore_ascii_case("Bearer").then(|| token.trim())
    }

    /// Sends `value` as the JSON body.
    pub fn json(mut self, value: &impl Serialize) -> Self {
        self.body = serde_json::to_vec(value).ok();
        self.header("Content-Type", "application/json")
    }

    /// Sends a body that is neither JSON nor a form, such as XML or bytes:
    /// `Request::post(url).body("text/xml", document)`. For a file see
    /// [`Request::upload`].
    pub fn body(mut self, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        self.body = Some(body.into());
        self.header("Content-Type", content_type)
    }

    /// Sends the request; `done` runs on the main thread with the answer.
    /// The base address and headers set with [`http::set_base_url`] and
    /// [`http::set_header`] are applied first.
    pub fn send(self, done: impl FnOnce(Result<Response, String>) + 'static) {
        if let Some(message) = unencrypted(&absolute(self.url.clone())) {
            return after(0, move || done(Err(message)));
        }
        if let Some((request, done)) = crate::testing::hold(self.with_defaults(), Box::new(done)) {
            platform().http(request, done);
        }
    }

    /// Like [`send`](Request::send), for a request that the user can stop:
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Report() -> impl IntoView {
    ///     let running = signal(None::<Sending>);
    ///     let start = move || {
    ///         let sending = Request::get("https://example.com/report").start(move |answer| {
    ///             running.set(None);
    ///             alert("Report", &answer.map_or_else(|error| error, |answer| answer.text()));
    ///         });
    ///         running.set(Some(sending));
    ///     };
    ///     let stop = move || {
    ///         if let Some(sending) = running.get_untracked() {
    ///             sending.cancel();
    ///             running.set(None);
    ///         }
    ///     };
    ///     ux! {
    ///         if running.with(Option::is_some) {
    ///             Button { on_click: stop, "Stop" }
    ///         } else {
    ///             Button { on_click: start, "Load" }
    ///         }
    ///     }
    /// }
    /// # let app = uxide::headless::Headless::mount(Report);
    /// # app.click("Load");
    /// # app.click("Stop");
    /// # app.respond("https://example.com/report", Ok((200, "late")));
    /// # assert!(app.dialogs().is_empty());
    /// # assert_eq!(app.buttons(), ["Load"]);
    /// ```
    pub fn start(self, done: impl FnOnce(Result<Response, String>) + 'static) -> Sending {
        let sending = Sending(Rc::new(RefCell::new(None)));
        let is_wanted = Rc::new(Cell::new(true));
        let (own, wanted) = (sending.clone(), is_wanted.clone());
        let done = move |answer| {
            own.0.take();
            if wanted.get() {
                done(answer);
            }
        };
        let cancel: Box<dyn FnOnce()> = if let Some(message) = unencrypted(&absolute(self.url.clone())) {
            after(0, move || done(Err(message)));
            Box::new(|| {})
        } else if let Some((request, done)) = crate::testing::hold(self.with_defaults(), Box::new(done)) {
            platform().http_to_stop(request, done)
        } else {
            Box::new(|| {})
        };
        sending.0.replace(Some(Box::new(move || {
            is_wanted.set(false);
            cancel();
        })));
        sending
    }

    /// The request with the base address and the headers of the app.
    pub(crate) fn with_defaults(mut self) -> Request {
        self.url = absolute(self.url);
        DEFAULTS.with_borrow(|defaults| {
            // What signs the user in at the app's server is nobody else's business.
            let base = &defaults.base_url;
            if !base.is_empty() && self.url.contains("://") && origin(&self.url) != origin(base) {
                return;
            }
            for (name, value) in &defaults.headers {
                // A header set on the request itself wins.
                if !self.headers.iter().any(|(own, _)| own.eq_ignore_ascii_case(name)) {
                    self.headers.push((name.clone(), value.clone()));
                }
            }
        });
        self
    }

    /// Sends the request and decodes a successful JSON answer into `T`.
    pub fn send_json<T: DeserializeOwned>(self, done: impl FnOnce(Result<T, String>) + 'static) {
        self.send(move |result| done(result.and_then(decode)));
    }
}

/// A request on its way, from [`Request::start`].
#[derive(Clone)]
pub struct Sending(Rc<RefCell<Option<Stop>>>);

type Stop = Box<dyn FnOnce()>;

impl Sending {
    /// Stops it, and `done` never runs. On iOS, macOS and Linux the connection is closed; Android and
    /// the web let the request end and throw its answer away. Whether the server has done something already
    /// nobody knows.
    pub fn cancel(&self) {
        let cancel = self.0.take();
        if let Some(cancel) = cancel {
            cancel();
        }
    }
}

/// The part of an address that says which server it is: `https://example.com`.
pub(crate) fn origin(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", ""));
    let server = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    format!("{scheme}://{server}").to_ascii_lowercase()
}

/// Turns an answer into `T`, treating statuses outside 200..300 as errors.
fn decode<T: DeserializeOwned>(response: Response) -> Result<T, String> {
    if (200..300).contains(&response.status) {
        response.json()
    } else {
        Err(format!("The server answered {}", response.status))
    }
}

/// Runs when the user confirms a dialog.
pub type Confirmed = Box<dyn FnOnce()>;

/// Called with the result of an HTTP request, on the main thread.
pub type HttpDone = Box<dyn FnOnce(Result<Response, String>)>;

/// Builds the screen to show; runs once.
pub type BuildScreen = Box<dyn FnOnce() -> Node>;

/// A value given to `uxide run` with `--env NAME=VALUE` or under `[run.env]` in
/// `uxide.toml`: the address of a test server, an account to sign in with.
///
/// Only `uxide run` hands them over, so it is `None` in the app you ship. Values
/// for that one are built in with [`app_value!`](crate::app_value).
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| "");
/// let server = env("API_URL").unwrap_or("https://api.example.com".into());
/// # assert_eq!(server, "https://api.example.com");
/// # app.set_env("API_URL", "http://localhost:8008");
/// # assert_eq!(env("API_URL").as_deref(), Some("http://localhost:8008"));
/// ```
pub fn env(name: &str) -> Option<String> {
    platform().env(name)
}

/// Which folder [`Platform::folder`] is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Data,
    Cache,
}

/// The folder where the app may keep files of its own with `std::fs`, for
/// crates that ask for one: a database, a downloaded model, a log. It exists,
/// is part of the phone's backup and goes away with the app. Any thread may ask;
/// in a test with `Headless` only that of the test, since each test has its own.
///
/// `None` on the web, where there are no files: use `storage` there.
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| "");
/// if let Some(folder) = data_dir() {
///     std::fs::write(folder.join("notes.txt"), "Buy bread")?;
/// }
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn data_dir() -> Option<PathBuf> {
    made(Folder::Data)
}

/// Like [`data_dir`], for files the app can load or make again. The system may
/// delete them when space is short, and does not back them up.
pub fn cache_dir() -> Option<PathBuf> {
    made(Folder::Cache)
}

fn made(kind: Folder) -> Option<PathBuf> {
    // A library asks for them on a thread of its own too, where there is no backend.
    let folder = match try_platform() {
        Some(platform) => platform.folder(kind),
        None => folder_of_app(kind),
    }?;
    // On iOS the first one does not exist in a new app.
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// The services a backend provides.
pub trait Platform {
    /// Closes the keyboard, whichever field has it.
    fn hide_keyboard(&self) {}

    /// Forgets the pictures that were loaded, also those kept on the device.
    fn forget_pictures(&self) {}

    /// Shows a new screen on top of the current stack.
    fn push(&self, title: String, build: BuildScreen);
    /// Goes back one screen.
    fn pop(&self);
    /// Replaces every screen of the current stack with one new screen.
    fn replace(&self, title: String, build: BuildScreen);
    /// Leaves every pushed screen of the current stack.
    fn pop_to_root(&self);
    /// The user is at another address or has another number of screens to go
    /// back from. The web writes it into the browser's history.
    fn place_changed(&self, _place: &Place) {}
    /// Shows content in a sheet that slides up over the screen.
    /// The user closes it through [`crate::sheets::close_by_user`].
    /// With `over_cover` it belongs to a [`cover`](crate::cover), and otherwise
    /// to the app under it.
    fn sheet(&self, id: u64, over_cover: bool, build: BuildScreen);
    /// Shows a screen over everything, until [`Platform::uncover`].
    fn cover(&self, id: u64, build: BuildScreen);
    fn uncover(&self, id: u64);
    /// Closes a sheet, also one with others over it. It may be closed already.
    fn dismiss_sheet(&self, id: u64);
    /// Whether the user cannot close a sheet. For backends where the system
    /// closes it by itself.
    fn hold_sheet(&self, _id: u64, _held: bool) {}
    /// Calls `done` once, on the main thread, after `milliseconds`.
    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>);
    /// Calls `done` once, on the main thread, before the next frame, with the time
    /// at which that began on the clock of [`Platform::now`].
    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        self.timeout(16, Box::new(|| done(platform().now())));
    }
    /// Milliseconds on a clock that only moves forward, for measuring ages.
    fn now(&self) -> f64;
    /// Milliseconds since 1970.
    fn timestamp(&self) -> f64 {
        let passed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        passed.map_or(0.0, |passed| passed.as_secs_f64() * 1000.0)
    }
    /// The user's preferred language, like `en-US` or `pl`.
    fn locale(&self) -> String;
    /// Opens the system's share sheet with `text`.
    fn share(&self, text: &str);
    /// Sends a request and calls `done` on the main thread.
    fn http(&self, request: Request, done: HttpDone);
    /// Like [`http`](Platform::http); the returned function stops it. A platform that cannot do
    /// that lets the request end, and nobody hears of it.
    fn http_to_stop(&self, request: Request, done: HttpDone) -> Box<dyn FnOnce()> {
        self.http(request, done);
        Box::new(|| {})
    }
    /// Shows a dialog with one button, or, with `confirmed`, with a cancel
    /// button and a confirm button that runs it.
    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>);
    fn storage_get(&self, key: &str) -> Option<String>;
    /// Stores `value` under `key`, or removes the key when `None`.
    fn storage_set(&self, key: &str, value: Option<&str>);
    /// A value that `uxide run` was told to hand to the app.
    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
    /// The address of a file that ships with the app, by its encoded path.
    fn asset(&self, path: &str) -> String;
    /// The folder for the app's own files, or for files it can load again.
    /// `None` where there are no files.
    fn folder(&self, _kind: Folder) -> Option<PathBuf> {
        None
    }
    /// The local date and time, `2026-12-25T10:05`, of a moment in
    /// milliseconds since 1970, or of now.
    fn local_time(&self, at: Option<f64>) -> String;
    /// Starts a page in a browser again, with the newest version.
    fn reload(&self) {}
    /// Opens the settings of this app, where the platform has them.
    fn open_app_settings(&self) {}
    /// Opens `url` in the system's browser or the app that handles it.
    fn open_url(&self, url: &str);
    /// Puts `text` on the system clipboard.
    fn clipboard_set(&self, text: &str);
    /// Sets the title of the window, or that of the app with `None`. Only a computer has one.
    fn set_window_title(&self, _title: Option<&str>) {}
    /// Closes the window, and with it the app.
    fn close_window(&self) {}
    /// A short tap of the device's vibration motor, where there is one.
    fn haptic(&self);
    /// Whether the module has code here; only tests say no.
    fn has_module(&self, _module: &str) -> bool {
        true
    }
    /// Calls a function of a native module.
    fn native_call(&self, call: NativeCall) -> Cancel;
    /// Shows `message` over the app after a handler panicked.
    fn show_error(&self, message: &str);
}

/// Applied to every request the app sends.
#[derive(Default)]
struct Defaults {
    base_url: String,
    /// The app has said that its server may be asked without encryption.
    is_unencrypted_fine: bool,
    headers: Vec<(String, String)>,
}

thread_local! {
    static DEFAULTS: RefCell<Defaults> = RefCell::new(Defaults::default());
    /// Not dropped when a thread ends, see `tasks`.
    static PLATFORM: RefCell<ManuallyDrop<Option<Rc<dyn Platform>>>> = const { RefCell::new(ManuallyDrop::new(None)) };
    static LAST_PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// For the other half of a patchable app.
pub(crate) fn requests() -> News {
    DEFAULTS.with_borrow(|defaults| News::Requests {
        base_url: defaults.base_url.clone(),
        headers: defaults.headers.clone(),
        may_be_unencrypted: defaults.is_unencrypted_fine,
    })
}

pub(crate) fn hear_requests(base_url: String, headers: Vec<(String, String)>, is_unencrypted_fine: bool) {
    DEFAULTS.set(Defaults { base_url, headers, is_unencrypted_fine });
}

/// An address with the app's base address in front, unless it is complete.
pub(crate) fn absolute(url: String) -> String {
    if url.contains("://") {
        return url;
    }
    DEFAULTS.with_borrow(|defaults| format!("{}{url}", defaults.base_url.trim_end_matches('/')))
}

/// Why nothing goes to this address: it is the app's own server, without encryption, in
/// a release build. Anybody in the same Wi-Fi could read the token of the user there.
pub(crate) fn unencrypted(url: &str) -> Option<String> {
    DEFAULTS.with_borrow(|defaults| {
        let is_own = !defaults.base_url.is_empty() && origin(url) == origin(&defaults.base_url);
        (is_own && !defaults.is_unencrypted_fine && !cfg!(debug_assertions)).then(|| not_encrypted(url)).flatten()
    })
}

pub(crate) fn not_encrypted(url: &str) -> Option<String> {
    let origin = origin(url);
    let (scheme, server) = origin.split_once("://")?;
    // What stays on the device needs no encryption.
    let host = if server.starts_with('[') { server.split(']').next()? } else { server.split(':').next()? };
    let stays = matches!(host, "localhost" | "127.0.0.1" | "[::1");
    (scheme == "http" && !stays).then(|| {
        format!("{origin} is not encrypted, and a release build sends nothing there: use https, or `http::allow_unencrypted`")
    })
}

/// The folder on a thread without a backend: it is the same on all of them.
fn folder_of_app(kind: Folder) -> Option<PathBuf> {
    #[cfg(target_os = "ios")]
    return crate::ios::folder(kind);
    #[cfg(target_os = "android")]
    return crate::android::folder(kind);
    #[cfg(uxide_gtk)]
    return Some(crate::gtk::storage::folder(kind));
    #[cfg(uxide_windows)]
    return Some(crate::windows::storage::folder(kind));
    #[cfg(not(any(target_os = "ios", target_os = "android", uxide_gtk, uxide_windows)))]
    {
        // Each test has its own, and another thread does not know of which test it is.
        let name = if kind == Folder::Data { "data_dir" } else { "cache_dir" };
        panic!(
            "`{name}()` was called on a thread that belongs to no app: in a test, ask for the folder on the thread of the test and hand the path over"
        )
    }
}

/// Installs the backend. Called by a backend before it mounts the app.
pub fn set_platform(platform: Rc<dyn Platform>) {
    let same = PLATFORM.with_borrow(|current| current.as_ref().is_some_and(|current| Rc::ptr_eq(current, &platform)));
    // Dropped at the end, when `platform()` works again: the cleanup of the
    // screens it owns may call it.
    let _old = swap_platform(Some(platform));
    if !same {
        router::remember();
        router::reset();
    }
}

/// The last step of a hot reload, once the new version of the app is on the
/// screen: opens the screens again that were open, and lets go of the state that
/// nobody has taken over.
#[allow(dead_code)]
pub(crate) fn finish_reload() {
    platform().timeout(
        0,
        Box::new(|| {
            guard(router::restore);
            let outcome = crate::hot::end();
            let what = format!("uxide: hot reload kept {} signals, reset {}", outcome.kept, outcome.dropped);
            #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
            web_sys::console::log_1(&what.into());
            #[cfg(not(all(target_arch = "wasm32", not(target_os = "wasi"))))]
            println!("{what}");
        }),
    );
}

/// Makes another backend the current one without telling the router, and
/// returns the one before. For taking a test's app down.
pub(crate) fn swap_platform(platform: Option<Rc<dyn Platform>>) -> Option<Rc<dyn Platform>> {
    PLATFORM.with_borrow_mut(|current| std::mem::replace(&mut **current, platform))
}

/// What the last panic on this thread said, with its place in the code.
pub(crate) fn take_panic_message() -> Option<String> {
    LAST_PANIC.take()
}

/// The backend, unless there is none yet or the app is about to end.
pub(crate) fn try_platform() -> Option<Rc<dyn Platform>> {
    PLATFORM.with(|platform| Option::clone(&*platform.try_borrow().ok()?))
}

/// The backend that runs the app. For the base of a package.
#[doc(hidden)]
pub fn platform() -> Rc<dyn Platform> {
    PLATFORM
        .with_borrow(|platform| Option::clone(platform))
        .expect("no platform on this thread: this can only be called on the main thread, while the app is running")
}

/// Remembers what a panic says, wherever it happens.
pub(crate) fn watch_panics() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = info.to_string();
            crate::crashes::panicked(&message);
            let _ = LAST_PANIC.try_with(|last| last.replace(Some(message)));
            previous(info);
        }));
    });
}

/// Runs app code and, if it panics, shows the message on screen instead of
/// closing the app. Backends wrap every event handler and callback in this.
pub fn guard(run: impl FnOnce()) {
    watch_panics();
    if catch_unwind(AssertUnwindSafe(run)).is_err() {
        reset_observer();
        let message = LAST_PANIC.take().unwrap_or_else(|| "The app hit an unexpected error.".to_string());
        crate::crashes::survived();
        crate::testing::panicked(&message);
        if let Some(platform) = PLATFORM.with_borrow(|platform| Option::clone(platform)) {
            platform.show_error(&message);
        }
    }
}

pub(crate) fn screen<V: IntoView>(
    kind: Kind,
    title: String,
    context: Context,
    build: impl FnOnce() -> V + 'static,
) -> BuildScreen {
    Box::new(move || {
        router::opened(kind, title);
        context.run(|| {
            crate::header::begin_screen();
            crate::returns::begin_screen(kind);
            build().into_view()
        })
    })
}

/// Shows a new screen on top of the current [`crate::Stack`], with a back
/// button. `build` runs once, when the screen appears.
pub fn push<V: IntoView>(title: impl Into<String>, build: impl FnOnce() -> V + 'static) {
    let context = Context::current();
    let title = title.into();
    platform().push(title.clone(), screen(Kind::Pushed, title, context, build));
}

/// Goes back to the previous screen.
pub fn pop() {
    platform().pop();
}

/// Closes every screen on top of the first one of the current
/// [`crate::Stack`], for example after deleting what they showed.
pub fn pop_to_root() {
    platform().pop_to_root();
}

/// Replaces every screen of the current [`crate::Stack`] with a new one, with
/// no way back: for moving from sign-in to the app, or the other way.
pub fn replace<V: IntoView>(title: impl Into<String>, build: impl FnOnce() -> V + 'static) {
    let context = Context::current();
    let title = title.into();
    platform().replace(title.clone(), screen(Kind::Replaced, title, context, build));
}

/// Shows content in a sheet that slides up from the bottom, over the current
/// screen. It is as tall as its content needs, scrolls when that is more
/// than the screen, and closes when swiped down or with [`dismiss`](crate::dismiss).
///
/// [`Sheet::open`] does the same and returns a handle, to close this one or to
/// hear when the user does.
pub fn sheet<V: IntoView>(build: impl FnOnce() -> V + 'static) {
    Sheet::open(build);
}

/// Calls `run` once after `milliseconds`.
pub fn after(milliseconds: u32, run: impl FnOnce() + 'static) {
    let context = Context::current();
    platform().timeout(milliseconds, Box::new(move || context.run(run)));
}

/// Calls `run` every `milliseconds`, for as long as the screen (or `if`
/// branch) that started it is shown.
pub fn every(milliseconds: u32, run: impl Fn() + 'static) {
    // Dies with the screen, which stops the repetition.
    let on_screen = signal(());
    fn tick(milliseconds: u32, on_screen: Signal<()>, run: std::rc::Rc<dyn Fn()>) {
        after(milliseconds, move || {
            if on_screen.is_alive() {
                run();
                tick(milliseconds, on_screen, run);
            }
        });
    }
    tick(milliseconds, on_screen, std::rc::Rc::new(run));
}

/// Milliseconds on a clock that only moves forward. The difference between
/// two readings is how much time passed. For the time of day see [`timestamp`].
pub fn now() -> f64 {
    platform().now()
}

/// This moment in milliseconds since 1970, the same on every platform. For
/// `Date::at` and `Time::at`, or to compare with what a server says. The user
/// can change the clock; to measure how long something takes use [`now`].
/// Without an app, in a test of a plain function, it is the computer's time.
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| "");
/// # app.set_time(1_782_000_000_000.0);
/// let expires = 1_781_000_000_000.0;
/// let is_valid = timestamp() < expires;
/// # assert!(!is_valid);
/// # assert_eq!(Date::today(), Date::at(timestamp()));
/// ```
pub fn timestamp() -> f64 {
    let from_system = || {
        let passed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        passed.map_or(0.0, |passed| passed.as_secs_f64() * 1000.0)
    };
    // A test of a plain function has no app.
    try_platform().map_or_else(from_system, |platform| platform.timestamp())
}

/// The user's preferred language, like `en-US` or `pl`.
pub fn locale() -> String {
    platform().locale()
}

/// Opens the system's share sheet with `text` (a message or a link).
pub fn share(text: &str) {
    platform().share(text);
}

/// Opens `url` in the system's browser or the app that handles it.
pub fn open_url(url: &str) {
    platform().open_url(url);
}

/// Shows a message the user has to dismiss. The message is a text or anything that has one, such as
/// an error: `alert("Not saved", &error)`.
pub fn alert(title: &str, message: &(impl std::fmt::Display + ?Sized)) {
    Dialog::new(title).message(message.to_string()).show();
}

/// Asks the user to confirm; `confirmed` runs only if they do.
pub fn confirm(title: &str, message: &str, confirmed: impl FnOnce() + 'static) {
    Dialog::new(title).message(message).ask(confirmed);
}

/// A dialog with buttons of your own. [`alert`] and [`confirm`] are the short
/// forms.
///
/// ```
/// use uxide::prelude::*;
///
/// # fn delete() {}
/// # uxide::headless::Headless::mount(|| {
/// Dialog::new("Delete the entry?")
///     .message("It cannot be brought back.")
///     .action("Delete")
///     .cancel("Keep")
///     .destructive()
///     .ask(delete);
/// # ux! { View {} }
/// # });
/// ```
#[derive(Debug, Clone, Default)]
#[must_use = "a dialog appears with `show` or `ask`"]
pub struct Dialog {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) action: Option<String>,
    pub(crate) cancel: Option<String>,
    pub(crate) destructive: bool,
}

impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Dialog { title: title.into(), ..Self::default() }
    }

    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    /// The button that confirms; "OK" unless set.
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self
    }

    /// The button that closes the question; "Cancel" unless set.
    pub fn cancel(mut self, label: impl Into<String>) -> Self {
        self.cancel = Some(label.into());
        self
    }

    /// Marks the action as one that destroys something: its button is red.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// The title, the message, the two buttons and whether it destroys something. For
    /// the package's half of the boundary.
    #[doc(hidden)]
    pub fn parts(&self) -> (&str, &str, Option<&str>, Option<&str>, bool) {
        (&self.title, &self.message, self.action.as_deref(), self.cancel.as_deref(), self.destructive)
    }

    /// Shows the dialog with one button, to say something.
    pub fn show(self) {
        platform().dialog(&self, None);
    }

    /// Asks; `confirmed` runs only if the user picks the action.
    pub fn ask(self, confirmed: impl FnOnce() + 'static) {
        platform().dialog(&self, Some(Box::new(confirmed)));
    }
}

/// Copies `text` to the system clipboard.
pub fn copy_to_clipboard(text: &str) {
    platform().clipboard_set(text);
}

/// Gives a short physical tap, to confirm an action.
pub fn haptic() {
    platform().haptic();
}

/// Small values kept between launches, like settings or the last login.
pub mod storage {
    use super::platform;

    pub fn get(key: &str) -> Option<String> {
        platform().storage_get(key)
    }

    pub fn set(key: &str, value: &str) {
        platform().storage_set(key, Some(value));
    }

    pub fn remove(key: &str) {
        platform().storage_set(key, None);
    }

    /// Reads a value saved with [`set_json`]. `None` when nothing is saved
    /// under `key`, or when what is saved has another shape.
    pub fn get_json<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
        serde_json::from_str(&get(key)?).ok()
    }

    /// Saves any value that can be written as JSON: a list, a struct of yours.
    pub fn set_json(key: &str, value: &impl serde::Serialize) {
        if let Ok(json) = serde_json::to_string(value) {
            set(key, &json);
        }
    }
}

/// Plain HTTP requests. For data shown in the UI, [`fetch_json`] is easier.
pub mod http {
    use super::{DEFAULTS, Request, Response, requests};
    use crate::patches::inside::tell;

    /// Sets the address that requests with a path like `/posts` are sent to.
    ///
    /// Use `https`. With `http` a debug build works, and in a release build every
    /// request to this server fails, unless the server is on the device itself.
    pub fn set_base_url(url: &str) {
        DEFAULTS.with_borrow_mut(|defaults| defaults.base_url = url.to_string());
        tell(requests);
    }

    /// Lets a release build ask the server of [`set_base_url`] over `http`, for one in a
    /// network of your own. Others in this network can then read and change everything,
    /// also passwords. The systems have rules of their own on top of this.
    pub fn allow_unencrypted() {
        DEFAULTS.with_borrow_mut(|defaults| defaults.is_unencrypted_fine = true);
        tell(requests);
    }

    /// Sets a header for every request, such as `Authorization` after
    /// signing in; `None` removes it. With a [base address](set_base_url) it goes
    /// only to that server, and requests to others are sent without it.
    pub fn set_header(name: &str, value: Option<&str>) {
        DEFAULTS.with_borrow_mut(|defaults| {
            defaults.headers.retain(|(own, _)| !own.eq_ignore_ascii_case(name));
            if let Some(value) = value {
                defaults.headers.push((name.to_string(), value.to_string()));
            }
        });
        tell(requests);
    }

    /// Starts a GET request; `done` runs on the main thread with the answer.
    /// For other methods, headers or a body, build a [`Request`].
    pub fn get(url: &str, done: impl FnOnce(Result<Response, String>) + 'static) {
        Request::get(url).send(done);
    }
}

/// The state of data that is being fetched.
#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

/// Data fetched from the network, as a signal: use `match data.get() { ... }`
/// in `ux!` to show the loading, ready and failed states.
pub struct Resource<T> {
    state: Signal<Load<T>>,
    reloads: Signal<u32>,
}

impl<T> Clone for Resource<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Resource<T> {}

impl<T: Clone + 'static> Resource<T> {
    /// The current state. Inside `ux!` this subscribes to changes.
    pub fn get(&self) -> Load<T> {
        self.state.get()
    }

    /// Fetches the data again.
    pub fn reload(&self) {
        self.reloads.update(|count| *count += 1);
    }
}

/// Fetches `url` and decodes the JSON answer into `T`.
#[track_caller]
pub fn fetch_json<T: DeserializeOwned + 'static>(url: impl Into<String>) -> Resource<T> {
    let url = url.into();
    fetch_json_with(move || url.clone())
}

/// Like [`fetch_json`], with the address computed from signals: when they
/// change, the data is fetched again.
#[track_caller]
pub fn fetch_json_with<T: DeserializeOwned + 'static>(url: impl Fn() -> String + 'static) -> Resource<T> {
    let state = signal(Load::Loading);
    let reloads = signal(0u32);
    effect(move || {
        let request = reloads.get();
        let url = url();
        state.set(Load::Loading);
        http::get(&url, move |result| {
            // A newer request has started, or the screen is gone.
            if !reloads.is_alive() || reloads.get_untracked() != request {
                return;
            }
            state.set(result.and_then(decode).map_or_else(Load::Failed, Load::Ready));
        });
    });
    Resource { state, reloads }
}
