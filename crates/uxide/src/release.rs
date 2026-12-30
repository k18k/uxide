//! After the release: which version this is, and switches that a file on a
//! server turns off.

use std::cell::RefCell;
use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use serde_json::Value;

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
    /// The variant that was built, such as `staging` for `--variant staging`.
    pub variant: Option<String>,
}

static INFO: OnceLock<AppInfo> = OnceLock::new();

/// `#[uxide::main]` calls this with what is in `uxide.toml`.
#[doc(hidden)]
pub fn set_app(name: &str, id: &str, version: &str, build: u32, variant: &str) {
    let variant = (!variant.is_empty()).then(|| variant.to_string());
    let _ = INFO.set(AppInfo { name: name.into(), id: id.into(), version: version.into(), build, variant });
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
    let unknown =
        || AppInfo { name: String::new(), id: String::new(), version: "1.0.0".into(), build: 1, variant: None };
    INFO.get().cloned().unwrap_or_else(unknown)
}

#[cfg(target_os = "wasi")]
thread_local! {
    static PLATFORM: std::cell::Cell<&'static str> = const { std::cell::Cell::new("headless") };
}

#[cfg(all(feature = "patchable", target_os = "wasi"))]
pub(crate) fn runs_on(name: &str) {
    PLATFORM.set(match name {
        "ios" => "ios",
        "android" => "android",
        _ => "headless",
    });
}

/// `ios`, `android`, `web`, `gtk`, `mac` or `windows`; `headless` in tests.
pub(crate) fn platform_name() -> &'static str {
    // A package is the same for all phones, and is told where it runs.
    #[cfg(target_os = "wasi")]
    return PLATFORM.get();
    #[cfg(not(target_os = "wasi"))]
    if cfg!(target_abi = "macabi") {
        "mac"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_arch = "wasm32") {
        "web"
    } else if cfg!(all(uxide_desktop, target_os = "linux")) {
        "gtk"
    } else if cfg!(all(uxide_desktop, target_os = "windows")) {
        "windows"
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

fn learn(all: Value) {
    flags().set(all.clone());
    crate::patches::inside::tell(|| crate::patches::inside::News::Flags(all));
}

/// For the other half of a patchable app: the file, if there is one.
pub(crate) fn known() -> Option<Value> {
    FLAGS.with_borrow(|flags| *flags).map(|flags| flags.get_untracked()).filter(|all| !all.is_null())
}

pub(crate) fn hear(all: Value) {
    if flags().with_untracked(|known| *known != all) {
        flags().set(all);
    }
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
        learn(kept);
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
                        learn(found);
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
    } else if platform_name() == "android" {
        open_url(&format!("market://details?id={}", app_info().id));
    } else {
        platform().reload();
    }
}
