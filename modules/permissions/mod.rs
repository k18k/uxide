//! Asking the user for the camera, the microphone and the like.

use std::cell::RefCell;

use uxide_macros::native_module;

use crate::context::Context;
use crate::module::Call;
use crate::reactive::{Signal, permanent_signal};

/// Whether the app may use something; see [`Permission::access`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// Not known yet: the system has not answered.
    #[default]
    Unknown,
    /// The user has not been asked.
    NotAsked,
    Granted,
    /// The user said no. Only the settings change that:
    /// [`open_app_settings`].
    Denied,
    /// Not up to the user, such as on a child's phone.
    Restricted,
}

impl Access {
    fn named(name: &str) -> Access {
        match name {
            "granted" => Access::Granted,
            "denied" => Access::Denied,
            "restricted" => Access::Restricted,
            _ => Access::NotAsked,
        }
    }
}

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

type Done = Box<dyn FnOnce(Access)>;

/// Something the app has to ask for.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Call() -> impl IntoView {
///     let status = signal("");
///     let start = move || {
///         Permission::Microphone.ask(move |granted| status.set(if granted { "Calling" } else { "" }));
///     };
///     // A browser has no such place, so an app for the web says what happens there.
///     let settings = || open_app_settings().or(|| alert("No microphone", "Allow it in the browser.")).run();
///     ux! {
///         View {
///             Button { on_click: start, "Call" }
///             Text { text: status }
///             if Permission::Microphone.access() == Access::Denied {
///                 Text { "Calls need the microphone." }
///                 Button { on_click: settings, "Open Settings" }
///             }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Call);
/// # app.deny(Permission::Microphone);
/// # app.click("Call");
/// # assert_eq!(app.texts(), ["", "Calls need the microphone."]);
/// ```
///
/// iOS wants a text that says why, under `[ios.info]` in `uxide.toml`:
/// `NSMicrophoneUsageDescription` for this one. Android's manifest gets its entry
/// by itself. Take photos, choose files and plan notifications with their own
/// functions, which ask when needed.
#[derive(Clone, Copy)]
pub struct Permission {
    name: &'static str,
    /// Of this permission alone, so that an app contains no code for the others.
    ask: fn(bool, Done),
}

impl PartialEq for Permission {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl std::fmt::Debug for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Permission::{}", self.name)
    }
}

thread_local! {
    /// What is known, by the permission.
    static KNOWN: RefCell<Vec<(Permission, Signal<Access>)>> = const { RefCell::new(Vec::new()) };
}

impl Permission {
    /// Whether the app may use it. Reactive: it changes with the answer to
    /// [`Permission::ask`], and when the user comes back from the settings.
    pub fn access(self) -> Access {
        self.known().get()
    }

    /// Asks the user, unless they have answered before; `done` runs with whether
    /// the app may use it.
    pub fn ask(self, done: impl FnOnce(bool) + 'static) {
        let (known, context) = (self.known(), Context::current());
        (self.ask)(
            true,
            Box::new(move |access| {
                let is_new = known.get_untracked() != access;
                known.set(access);
                if is_new {
                    crate::patches::inside::tell(|| crate::patches::inside::News::Permissions);
                }
                context.run(|| done(access == Access::Granted));
            }),
        );
    }

    pub(crate) fn name(self) -> &'static str {
        self.name
    }

    fn known(self) -> Signal<Access> {
        let found = KNOWN.with_borrow(|known| known.iter().find(|(own, _)| *own == self).map(|(_, signal)| *signal));
        found.unwrap_or_else(|| {
            let known = permanent_signal(Access::Unknown);
            KNOWN.with_borrow_mut(|all| all.push((self, known)));
            self.look(known);
            known
        })
    }

    fn look(self, known: Signal<Access>) {
        let seen = move |access| {
            if known.get_untracked() != access {
                known.set(access);
            }
        };
        (self.ask)(false, Box::new(seen));
    }
}

/// The app is in front again: the user may have been in the settings.
pub(crate) fn look_again() {
    let known = KNOWN.with_borrow(Clone::clone);
    for (permission, signal) in known {
        permission.look(signal);
    }
}

/// Forgets what an app in another test was allowed.
pub(crate) fn forget() {
    KNOWN.take();
}

/// Opens the settings of this app, where a user can allow what they refused. On a Mac
/// it is the page that lists what each app may use.
///
/// Browsers, Linux and Windows have no such place. An app for one of them does not
/// compile until it says what happens there:
///
/// ```
/// use uxide::prelude::*;
///
/// # let app = uxide::headless::Headless::mount(|| {
/// ux! {
///     Button {
///         on_click: || open_app_settings().or(|| alert("No camera", "Allow it in the browser.")).run(),
///         "Open Settings"
///     }
/// }
/// # });
/// # app.click("Open Settings");
/// # assert_eq!(app.native_calls(), ["AppSettings.open({})"]);
/// ```
pub fn open_app_settings<List>() -> Call<AppSettings, (), List> {
    AppSettings::open()
}

/// The module behind [`open_app_settings`].
#[native_module(ios = "UxideAppSettings", android = "dev.uxide.AppSettings", mac)]
pub trait AppSettings {
    fn open();
}

macro_rules! permissions {
    ($($(#[$doc:meta])* $name:ident, $module:ident, $swift:literal, $web:literal, [$($android:literal),*];)*) => {
        #[allow(non_upper_case_globals)]
        impl Permission {
            $(
                $(#[$doc])*
                pub const $name: Permission = Permission {
                    name: stringify!($name),
                    ask: |ask, done| {
                        let names = vec![$($android.to_string()),*];
                        $module::access(ask, $web, names).then(move |answer| done(Access::named(&answer)));
                    },
                };
            )*
        }

        $(
            #[native_module(ios = $swift, android = "dev.uxide.Access", web = "UxideAccess", gtk = gtk, windows = windows, mac)]
            trait $module {
                /// Tells what the user has answered, after asking them if `ask`.
                fn access(ask: bool, name: String, permissions: Vec<String>) -> String;
            }
        )*
    };
}

permissions! {
    /// `NSCameraUsageDescription` on iOS.
    Camera, AccessCamera, "UxideAccessCamera", "camera", ["android.permission.CAMERA"];
    /// `NSMicrophoneUsageDescription` on iOS.
    Microphone, AccessMicrophone, "UxideAccessMicrophone", "microphone", ["android.permission.RECORD_AUDIO"];
    /// Where the user is, while the app is in front.
    /// `NSLocationWhenInUseUsageDescription` on iOS.
    Location, AccessLocation, "UxideAccessLocation", "geolocation",
        ["android.permission.ACCESS_FINE_LOCATION", "android.permission.ACCESS_COARSE_LOCATION"];
    /// `NSContactsUsageDescription` on iOS. Browsers have none.
    Contacts, AccessContacts, "UxideAccessContacts", "contacts", ["android.permission.READ_CONTACTS"];
    /// All photos of the user, for native code of your own. [`pick_photo`](crate::pick_photo)
    /// works without it. `NSPhotoLibraryUsageDescription` on iOS.
    Photos, AccessPhotos, "UxideAccessPhotos", "photos", ["android.permission.READ_MEDIA_IMAGES"];
    Notifications, AccessNotifications, "UxideAccessNotifications", "notifications",
        ["android.permission.POST_NOTIFICATIONS"];
    /// Following the user through apps and websites of other companies, for
    /// advertising: App Tracking Transparency of iOS, with
    /// `NSUserTrackingUsageDescription`. Analytics of your own app need no
    /// question. Android and browsers have no such question and answer `Granted`,
    /// which says nothing about the laws where the user lives.
    Tracking, AccessTracking, "UxideAccessTracking", "tracking", [];
}
