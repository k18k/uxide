//! What went wrong the last time.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;

use serde_json::{Map, Value, json};
use uxide_macros::native_module;

use crate::release::{AppInfo, app_info, platform_name};
use crate::{storage, timestamp};

#[native_module(ios = "UxideCrashes", android = "dev.uxide.Crashes", mac)]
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
