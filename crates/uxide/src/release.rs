//! After the release: which version this is, switches that a file on a server
//! turns off, and what went wrong the last time.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::ThreadId;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use uxide_macros::native_module;

use crate::platform::{Request, platform};
use crate::reactive::{Signal, effect, permanent_signal, untrack};
use crate::{app_active, open_url, storage, timestamp};

// ---------------------------------------------------------------------------
// The app
// ---------------------------------------------------------------------------

/// What `uxide.toml` says about the app; see [`app_info`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    pub id: String,
    /// The version people see, like `1.2.0`.
    pub version: String,
    /// The number that grows with every upload.
    pub build: u32,
}

static INFO: OnceLock<AppInfo> = OnceLock::new();

/// `#[uxide::main]` calls this with what is in `uxide.toml`.
#[doc(hidden)]
pub fn set_app(name: &str, id: &str, version: &str, build: u32) {
    let _ = INFO.set(AppInfo { name: name.into(), id: id.into(), version: version.into(), build });
}

/// The name, the id, the version and the build of the app, from `uxide.toml`:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn About() -> impl IntoView {
///     let AppInfo { version, build, .. } = app_info();
///     ux! { Text { "Version {version} ({build})" } }
/// }
/// # let app = uxide::headless::Headless::mount(About);
/// # assert_eq!(app.texts(), ["Version 1.0.0 (1)"]);
/// ```
pub fn app_info() -> AppInfo {
    let unknown = || AppInfo { name: String::new(), id: String::new(), version: "1.0.0".into(), build: 1 };
    INFO.get().cloned().unwrap_or_else(unknown)
}

/// `ios`, `android` or `web`; `headless` in tests.
fn platform_name() -> &'static str {
    if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_arch = "wasm32") {
        "web"
    } else {
        "headless"
    }
}

// ---------------------------------------------------------------------------
// Switches
// ---------------------------------------------------------------------------

/// Where the last answer is kept.
const KEPT: &str = "uxide.flags";
/// How old an answer may be when the user comes back to the app.
const FRESH: f64 = 10.0 * 60.0 * 1000.0;

thread_local! {
    static FLAGS: RefCell<Option<Signal<Value>>> = const { RefCell::new(None) };
}

fn flags() -> Signal<Value> {
    FLAGS.with_borrow_mut(|flags| *flags.get_or_insert_with(|| permanent_signal(Value::Null)))
}

/// Forgets the switches of the app in another test.
pub(crate) fn forget() {
    FLAGS.take();
}

/// Loads switches from a JSON file on any server, for turning off what does not
/// work in a version that is out already. Call it in the root component:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     load_flags("https://example.com/app.json");
///     ux! {
///         View {
///             if update_required() {
///                 Text { "This version is too old." }
///                 Button { on_click: open_store, "Update" }
///             } else if flag("new-checkout", true) {
///                 Text { "The new checkout" }
///             } else {
///                 Text { "The old checkout" }
///             }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(App);
/// assert_eq!(app.texts(), ["The new checkout"]);
/// app.respond("https://example.com/app.json", Ok((200, r#"{ "flags": { "new-checkout": false } }"#)));
/// assert_eq!(app.texts(), ["The old checkout"]);
/// ```
///
/// The file, of which every part may be missing:
///
/// ```json
/// {
///   "flags": { "new-checkout": false, "items-per-page": 20 },
///   "minimum_build": { "ios": 12, "android": 14 },
///   "store": { "ios": "https://apps.apple.com/app/id123456789" }
/// }
/// ```
///
/// The last answer is kept, so it also counts without a connection and from the
/// first moment of the next start. The file is loaded again when the user comes
/// back to the app after ten minutes.
pub fn load_flags(url: impl Into<String>) {
    let (url, all) = (url.into(), flags());
    if let Some(kept) = storage::get(KEPT).and_then(|kept| serde_json::from_str(&kept).ok()) {
        all.set(kept);
    }
    let last = RefCell::new(None::<f64>);
    effect(move || {
        let is_old = last.borrow().is_none_or(|last| timestamp() - last > FRESH);
        if !app_active() || !is_old {
            return;
        }
        last.replace(Some(timestamp()));
        untrack(|| {
            Request::get(url.clone()).send(move |answer| {
                let Ok(answer) = answer else { return };
                if answer.status == 200
                    && let Ok(found) = serde_json::from_slice::<Value>(&answer.body)
                    && found.is_object()
                {
                    storage::set(KEPT, &found.to_string());
                    if untrack(|| all.get()) != found {
                        all.set(found);
                    }
                }
            });
        });
    });
}

/// Whether something is on, as the file of [`load_flags`] says; `default` if it
/// does not say. Follows the file.
pub fn flag(name: &str, default: bool) -> bool {
    flag_value(name, default)
}

/// A number, a text or anything else that serde reads, from the file of
/// [`load_flags`]: `flag_value("items-per-page", 20)`.
pub fn flag_value<T: DeserializeOwned>(name: &str, default: T) -> T {
    let found = flags().with(|flags| flags["flags"].get(name).cloned());
    found.and_then(|found| serde_json::from_value(found).ok()).unwrap_or(default)
}

/// Whether this build is older than `minimum_build` in the file of
/// [`load_flags`]. Follows the file.
pub fn update_required() -> bool {
    let minimum = flags().with(|flags| match &flags["minimum_build"] {
        Value::Object(each) => each.get(platform_name()).and_then(Value::as_u64),
        all => all.as_u64(),
    });
    minimum.is_some_and(|minimum| u64::from(app_info().build) < minimum)
}

/// Opens the page of the app in the store. For the App Store its address has to
/// be in the file of [`load_flags`], under `store`. A page in a browser is
/// loaded again instead.
pub fn open_store() {
    let own = flags().with_untracked(|flags| flags["store"][platform_name()].as_str().map(str::to_string));
    if let Some(address) = own {
        open_url(&address);
    } else if cfg!(target_os = "android") {
        open_url(&format!("market://details?id={}", app_info().id));
    } else {
        platform().reload();
    }
}

// ---------------------------------------------------------------------------
// Crashes
// ---------------------------------------------------------------------------

#[native_module(ios = "UxideCrashes", android = "dev.uxide.Crashes")]
trait Crashes {
    /// Writes what Swift or Kotlin code could not handle to the file, together
    /// with `about`.
    fn watch(file: String, about: String);
}

/// What went wrong; see [`on_crash_report`].
#[derive(Debug, Clone, PartialEq)]
pub struct CrashReport {
    /// The message, with the file and the line for a panic in Rust.
    pub message: String,
    /// Whether the app has ended. A panic in a handler shows its message, and
    /// the app goes on.
    pub ended: bool,
    /// The address of the screen, like `/orders/7`.
    pub screen: String,
    pub version: String,
    pub build: u32,
    /// `ios`, `android` or `web`.
    pub platform: String,
    /// When it happened, in milliseconds since 1970.
    pub time: f64,
    /// Everything as JSON, to send to a server of yours. `uxide symbolicate`
    /// reads it and names the functions and lines that led there.
    pub json: String,
}

impl CrashReport {
    fn read(json: &str) -> Option<CrashReport> {
        let report: Value = serde_json::from_str(json).ok()?;
        let text = |name: &str| report[name].as_str().unwrap_or_default().to_string();
        Some(CrashReport {
            message: text("message"),
            ended: report["ended"] == true,
            screen: text("screen"),
            version: text("version"),
            build: report["build"].as_u64().and_then(|build| build.try_into().ok()).unwrap_or_default(),
            platform: text("platform"),
            time: report["time"].as_f64().unwrap_or_default(),
            json: json.to_string(),
        })
    }
}

/// Where to write a report. Without it nothing is written.
struct Watch {
    file: Option<PathBuf>,
    main: ThreadId,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

/// The same in a browser, which has no files.
const CRASH: &str = "uxide.crash";

/// Hands over what went wrong before: once, at the next start of the app. Call
/// it in the root component.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     on_crash_report(|report| {
///         let request = Request { body: Some(report.json.into_bytes()), ..Request::post("https://example.com/crashes") };
///         request.send(|_| {});
///     });
///     ux! { Text { "Hello" } }
/// }
/// # uxide::headless::Headless::mount(App);
/// ```
///
/// Uxide itself sends nothing; ask your users if you do. It sees panics in
/// Rust and exceptions that Swift, Objective-C and Kotlin code does not
/// handle. It does not see when the system ends the app, for example because
/// the memory is full, or when unsafe code damages it.
pub fn on_crash_report(handle: impl FnOnce(CrashReport) + 'static) {
    let file = crate::data_dir().map(|folder| folder.join("uxide-crash.json"));
    let last = match &file {
        Some(file) => std::fs::read_to_string(file).ok().inspect(|_| {
            let _ = std::fs::remove_file(file);
        }),
        None => storage::get(CRASH).inspect(|_| storage::remove(CRASH)),
    };
    if let Some(file) = &file
        && cfg!(any(target_os = "ios", target_os = "android"))
    {
        let about = Value::Object(about()).to_string();
        Crashes::watch(file.display().to_string(), about).or(|| ()).run();
    }
    let watch = Watch { file, main: std::thread::current().id() };
    WATCH.lock().unwrap_or_else(PoisonError::into_inner).replace(watch);
    crate::platform::watch_panics();
    if let Some(report) = last.and_then(|last| CrashReport::read(&last)) {
        handle(report);
    }
}

/// What is known without a crash.
fn about() -> Map<String, Value> {
    let AppInfo { version, build, .. } = app_info();
    let about = json!({
        "platform": platform_name(), "version": version, "build": build, "arch": std::env::consts::ARCH,
    });
    let Value::Object(about) = about else { return Map::new() };
    about
}

/// Writes down a panic, wherever it happens. Called while the thread is still
/// at that place.
pub(crate) fn panicked(message: &str) {
    let watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(watch) = &*watch else {
        return;
    };
    let mut report = about();
    let is_main = std::thread::current().id() == watch.main;
    // Other tests run at the same time.
    if !is_main && platform_name() == "headless" {
        return;
    }
    report.insert("message".into(), message.into());
    // Another thread ends alone.
    report.insert("ended".into(), is_main.into());
    report.insert("screen".into(), crate::router::last_address().into());
    let now = std::time::SystemTime::now;
    if !cfg!(target_arch = "wasm32")
        && let Ok(time) = now().duration_since(std::time::UNIX_EPOCH)
    {
        report.insert("time".into(), (time.as_millis() as f64).into());
    } else if cfg!(target_arch = "wasm32") {
        report.insert("time".into(), timestamp().into());
    }
    report.insert("addresses".into(), addresses().into());
    write(watch, &report);
}

/// The panic was in a handler, and the app goes on.
pub(crate) fn survived() {
    let watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(watch) = &*watch else {
        return;
    };
    let written = match &watch.file {
        Some(file) => std::fs::read_to_string(file).ok(),
        None => storage::get(CRASH),
    };
    if let Some(Value::Object(mut report)) = written.and_then(|written| serde_json::from_str(&written).ok()) {
        report.insert("ended".into(), false.into());
        write(watch, &report);
    }
}

fn write(watch: &Watch, report: &Map<String, Value>) {
    let report = serde_json::to_string(report).unwrap_or_default();
    match &watch.file {
        Some(file) => {
            let _ = std::fs::write(file, report);
        }
        None => storage::set(CRASH, &report),
    }
}

/// The places in the app's code that led here, counted from its beginning, for
/// `uxide symbolicate`.
#[cfg(any(target_os = "ios", target_os = "android"))]
fn addresses() -> Vec<String> {
    use std::ffi::{c_char, c_int, c_void};

    #[repr(C)]
    struct Found {
        file: *const c_char,
        base: *const c_void,
        name: *const c_char,
        address: *const c_void,
    }

    unsafe extern "C-unwind" {
        fn _Unwind_Backtrace(each: extern "C-unwind" fn(*mut c_void, *mut c_void) -> c_int, data: *mut c_void)
        -> c_int;
        fn _Unwind_GetIP(frame: *mut c_void) -> usize;
        fn dladdr(address: *const c_void, found: *mut Found) -> c_int;
    }

    extern "C-unwind" fn keep(frame: *mut c_void, data: *mut c_void) -> c_int {
        // SAFETY: `data` is the vector given below, and `frame` the one that the
        // unwinder is at.
        unsafe { (*data.cast::<Vec<usize>>()).push(_Unwind_GetIP(frame)) };
        0
    }

    let base = |address: usize| {
        let mut found =
            Found { file: std::ptr::null(), base: std::ptr::null(), name: std::ptr::null(), address: std::ptr::null() };
        // SAFETY: `dladdr` only compares the address, and fills in `found`.
        let is_known = unsafe { dladdr(address as *const c_void, &raw mut found) } != 0;
        is_known.then_some(found.base as usize)
    };
    let mut all: Vec<usize> = Vec::new();
    // SAFETY: `keep` gets the vector, which outlives the call.
    unsafe { _Unwind_Backtrace(keep, (&raw mut all).cast()) };
    let own = base(addresses as fn() -> Vec<String> as usize);
    let in_app = all.into_iter().filter(|address| own.is_some() && base(*address) == own);
    // The call is before the place to return to.
    in_app.map(|address| hex(address - own.unwrap_or_default() - 1)).collect()
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn addresses() -> Vec<String> {
    Vec::new()
}

#[allow(dead_code)]
fn hex(number: usize) -> String {
    let mut text = String::new();
    let _ = write!(text, "{number:#x}");
    text
}
