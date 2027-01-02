//! `uxide`: write a mobile app in Rust and render it with the platform's
//! native views.
//!
//! A component is a function that runs **once** and returns a tree of
//! elements. State lives in [`signal`]s; a text that mentions a signal is
//! bound to it, so changing the signal updates that one native view directly.
//! There is no virtual DOM, no re-rendering and no diffing.
//!
//! The [guide](https://docs.uxide.dev/) explains the framework step by step.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn App() -> impl IntoView {
//!     let count = signal(0);
//!
//!     ux! {
//!         View {
//!             padding: 24,
//!             gap: 16,
//!
//!             Text { font_size: 24, "Hello Rust!" }
//!             Text { "Counter: {count}" }
//!             Button {
//!                 on_click: move || count.update(|n| *n += 1),
//!                 "Increment"
//!             }
//!         }
//!     }
//! }
//!
//! // Mount it without a screen and click the button.
//! let app = uxide::headless::Headless::mount(App);
//! app.click("Increment");
//! assert_eq!(app.texts(), ["Hello Rust!", "Counter: 1"]);
//! ```

// Clippy misreads what `thread_local!` expands to on Android.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

// Lets the macros' `::uxide::...` paths resolve inside this crate too.
extern crate self as uxide;

// A server and an app with a window are two builds, also on one computer. Together they would put the
// code of the server into the app.
#[cfg(all(any(uxide_gtk, uxide_windows), feature = "server"))]
compile_error!(
    "`--cfg uxide_gtk` and `--cfg uxide_windows` build an app, and the feature `server` of `uxide` builds a server. \
     Build the two on their own: the app without the feature, the server without the switch."
);
#[cfg(any(all(uxide_gtk, not(target_os = "linux")), all(uxide_windows, not(target_os = "windows"))))]
compile_error!(
    "`--cfg uxide_gtk` is for Linux and `--cfg uxide_windows` for Windows only. `uxide run mac` builds an app for \
     macOS without a switch."
);

#[cfg(target_os = "android")]
pub mod android;
mod assets;
mod bytes;
pub mod canvas;
pub mod context;
mod covers;
mod data;
mod forms;
mod frames;
mod gradient;
#[cfg(uxide_gtk)]
pub mod gtk;
mod handles;
mod header;
pub mod headless;
mod icon;
mod icon_button;
#[cfg(target_os = "ios")]
pub mod ios;
mod language;
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    all(target_arch = "wasm32", not(target_os = "wasi")),
    uxide_gtk,
    uxide_windows
))]
mod late;
#[cfg(any(target_os = "ios", uxide_gtk, uxide_windows, test))]
mod layout;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
mod library;
pub mod module;
#[cfg(test)]
mod pages;
pub mod patches;
mod platform;
mod prop;
mod query;
mod reactive;
mod release;
mod returns;
pub mod router;
pub mod rpc;
#[cfg(all(
    feature = "server",
    not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))
))]
pub mod server;
pub mod sheets;
mod split;
#[macro_use]
pub mod targets;
mod stored;
pub mod tasks;
mod theme;
pub mod view;
mod visits;
mod wake;
#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
pub mod web;
mod window;
#[cfg(uxide_windows)]
pub mod windows;

/// What `#[uxide::main]` adds for `gtk` and `windows`: the function that the generated program calls.
/// Here and not in the macro, because the crate of the app does not know the names of the switches.
#[cfg(uxide_gtk)]
#[doc(hidden)]
#[macro_export]
macro_rules! __native_main {
    ($main:ident, gtk($($gtk:literal),*), windows($($windows:literal),*)) => {
        #[unsafe(no_mangle)]
        extern "Rust" fn __uxide_run() -> ::std::process::ExitCode {
            ::uxide::gtk::set_sizes($($gtk),*);
            ::uxide::gtk::run($main)
        }
    };
}

#[cfg(uxide_windows)]
#[doc(hidden)]
#[macro_export]
macro_rules! __native_main {
    ($main:ident, gtk($($gtk:literal),*), windows($($windows:literal),*)) => {
        #[unsafe(no_mangle)]
        extern "Rust" fn __uxide_run() -> ::std::process::ExitCode {
            ::uxide::windows::set_config($($windows),*);
            ::uxide::windows::run($main)
        }
    };
}

#[cfg(not(any(uxide_gtk, uxide_windows)))]
#[doc(hidden)]
#[macro_export]
macro_rules! __native_main {
    ($($anything:tt)*) => {};
}

/// The backend whose functions modules with code for both call.
#[cfg(uxide_gtk)]
pub(crate) use gtk as backend;
#[cfg(uxide_windows)]
pub(crate) use windows as backend;

// Modules with native code, in a folder each. An app contains the native half
// of those that it calls.
#[path = "../../../modules/biometrics/mod.rs"]
pub mod biometrics;
#[path = "../../../modules/call_sound/mod.rs"]
pub mod call_sound;
#[path = "../../../modules/calls/mod.rs"]
pub mod calls;
#[path = "../../../modules/camera/mod.rs"]
pub mod camera;
#[path = "../../../modules/contacts/mod.rs"]
pub mod contacts;
#[path = "../../../modules/controls/mod.rs"]
pub mod controls;
#[path = "../../../modules/crashes/mod.rs"]
pub mod crashes;
#[path = "../../../modules/database/mod.rs"]
pub mod database;
#[path = "../../../modules/dates/mod.rs"]
pub mod dates;
#[path = "../../../modules/exports/mod.rs"]
pub mod exports;
#[path = "../../../modules/files/mod.rs"]
pub mod files;
#[path = "../../../modules/folders/mod.rs"]
pub mod folders;
#[path = "../../../modules/format/mod.rs"]
pub mod format;
#[path = "../../../modules/inspect/mod.rs"]
pub mod inspect;
#[path = "../../../modules/jobs/mod.rs"]
pub mod jobs;
#[path = "../../../modules/keys/mod.rs"]
pub mod keys;
#[path = "../../../modules/location/mod.rs"]
pub mod location;
#[path = "../../../modules/lottie/mod.rs"]
pub mod lottie;
#[path = "../../../modules/media/mod.rs"]
pub mod media;
#[path = "../../../modules/menus/mod.rs"]
pub mod menus;
#[path = "../../../modules/notifications/mod.rs"]
pub mod notifications;
#[path = "../../../modules/permissions/mod.rs"]
pub mod permissions;
#[path = "../../../modules/photos/mod.rs"]
pub mod photos;
#[path = "../../../modules/recording/mod.rs"]
pub mod recording;
#[path = "../../../modules/reviews/mod.rs"]
pub mod reviews;
#[path = "../../../modules/ringing/mod.rs"]
pub mod ringing;
#[path = "../../../modules/scanning/mod.rs"]
pub mod scanning;
#[path = "../../../modules/screen/mod.rs"]
pub mod screen;
#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
#[path = "../../../modules/patches/mod.rs"]
mod seals;
#[path = "../../../modules/secrets/mod.rs"]
pub mod secrets;
#[path = "../../../modules/sign_in/mod.rs"]
pub mod sign_in;
#[path = "../../../modules/sockets/mod.rs"]
pub mod sockets;
#[path = "../../../modules/splash/mod.rs"]
pub mod splash;
#[path = "../../../modules/streams/mod.rs"]
pub mod streams;
#[path = "../../../modules/testing/mod.rs"]
pub mod testing;
#[path = "../../../modules/transfers/mod.rs"]
pub mod transfers;
#[path = "../../../modules/video/mod.rs"]
pub mod video;
#[path = "../../../modules/web_view/mod.rs"]
pub mod web_view;

use std::cell::RefCell;

pub use assets::{asset, read_asset};
pub use biometrics::Biometrics;
pub use bytes::Bytes;
pub use camera::take_photo;
pub use canvas::{Bounds, Point, Shape, Size};
pub use context::{Context, provide_context, try_use_context, use_context};
pub use controls::{Checkbox, ProgressBar, RadioGroup, Segments, Select, Slider};
pub use covers::cover;
pub use crashes::{CrashReport, on_crash_report};
pub use database::{Database, EncryptedDatabase, Rows, Sql};
pub use dates::{Date, NotADate, Time, pick_date, pick_time};
pub use exports::{save_file, share_file};
pub use files::{FormData, PickedFile, pick_file};
pub use folders::{FolderFile, Folders, UserFolder};
pub use format::DateStyle;
pub use forms::{Field, Form, FormItem, FormOf, form, set_form_words};
pub use frames::{next_frame, on_frame};
pub use gradient::{Fill, Gradient, Stop};
pub use handles::{Focus, Scroll, ScrollTo, focus_handle, scroll_handle};
pub use header::{Header, HeaderAction, HeaderButton, header_action, set_title};
pub use icon::{Segment, icons, parse_path};
pub use icon_button::{Handler, IconButton};
pub use inspect::open_inspector;
pub use jobs::{Job, background_job};
pub use keys::{Key, on_key, shortcut, shortcut_label};
#[doc(hidden)]
pub use language::chosen_language;
pub use language::{Count, Plural, Words, language, right_to_left, set_languages, set_words};
pub use lottie::Lottie;
pub use media::{Player, PlayerState, Video, play_sound, player};
pub use menus::MenuItem;
pub use module::{ElementRef, Events, element_ref};
pub use notifications::{Notification, Notifications};
pub use permissions::{Access, Permission, open_app_settings};
pub use photos::pick_photo;
pub use platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Load, Platform, Request, Resource, Response, Sending, after,
    alert, cache_dir, confirm, copy_to_clipboard, data_dir, env, every, fetch_json, fetch_json_with, guard, haptic,
    http, locale, now, open_url, pop, pop_to_root, push, replace, set_platform, share, sheet, storage, timestamp,
};
pub use prop::IntoProp;
pub use query::{
    AsyncMutation, Mutation, Query, QueryOptions, clear_cache, invalidate, mutation, mutation_async, query,
    query_async, query_data, query_options, query_with, set_query_data,
};
pub use reactive::{Scope, Signal, batch, effect, global_signal, hot, memo, on_cleanup, signal, untrack};
pub use recording::{Recording, record_audio};
#[doc(hidden)]
pub use release::set_app;
pub use release::{AppInfo, app_info, flag, flag_value, load_flags, open_store, update_required};
pub use returns::on_return;
pub use reviews::ask_for_review;
pub use router::{Route, RouteValue, address, go, routes};
pub use screen::{Orientation, keep_screen_on, lock_orientation};
pub use secrets::{GuardedSecrets, Secrets};
pub use sheets::{Dismissed, Sheet, dismiss};
pub use sign_in::{OAuth, sign_in, sign_in_at};
pub use sockets::{Socket, socket, socket_bytes, socket_text};
pub use splash::keep_splash_while;
pub use split::Split;
pub use stored::{Stored, stored};
pub use tasks::{MainThread, Runtime, answer, background, main_thread, set_runtime, sleep, spawn};
pub use theme::{Mode, Rgb, Theme, set_theme, set_theme_mode, theme, theme_mode};
pub use transfers::{Progress, Transfer};
pub use uxide_macros::{Route, app_value, component, main, native_module, t, tests, ux, wake};
pub use video::VideoFrames;
pub use view::{
    Align, Appear, Button, Canvas, Children, Color, ContentType, Drag, Dynamic, Frame, Icon, Image, IntoView, Justify,
    Keyboard, Layers, List, Native, Node, Pinch, Prop, ReturnKey, Row, ScrollView, Separators, Span, Spinner, Stack,
    Switch, Tab, Tabs, Text, TextInput, TextSource, Translucent, View, Weight,
};
pub use visits::{Visit, on_screen};
pub use web_view::{WebPage, WebView, web_page};
pub use window::{
    AppState, WindowSize, app_active, app_state, before_close, close_window, hide_keyboard, keyboard_visible,
    may_close, reduced_motion, set_app_state, set_keyboard_visible, set_reduced_motion, set_text_scale,
    set_window_size, text_scale, wide, window_size, window_title,
};

/// Called by `ux!` where an element has no name for screen readers. The
/// warning about something deprecated carries the advice.
#[doc(hidden)]
pub mod advice {
    #[deprecated(note = "this button has no name for people who use a screen reader: add `label: \"…\"`")]
    pub const fn button_without_a_name() {}

    #[deprecated(note = "this control has no name for people who use a screen reader: add `label: \"…\"`")]
    pub const fn control_without_a_name() {}

    #[deprecated(note = "this text field has no name for people who use a screen reader: add `label: \"…\"`")]
    pub const fn text_field_without_a_name() {}
}

/// Everything an app file needs: `use uxide::prelude::*;`
pub mod prelude {
    pub use crate::{
        Access, Align, AppInfo, AppState, Appear, Biometrics, Button, Bytes, Canvas, Checkbox, Children, Color,
        ContentType, CrashReport, Database, Date, DateStyle, Dialog, Dismissed, Drag, ElementRef, Events, Field, Fill,
        FolderFile, Folders, Form, FormData, FormItem, Gradient, GuardedSecrets, Handler, Icon, IconButton, Image,
        IntoProp, IntoView, Job, Justify, Key, Keyboard, Layers, List, Load, Lottie, MenuItem, Mode, Native,
        Notification, Notifications, OAuth, Orientation, Permission, PickedFile, Pinch, Player, PlayerState, Plural,
        Point, ProgressBar, Prop, QueryOptions, RadioGroup, Request, Resource, Response, ReturnKey, Route, Row,
        ScrollView, Secrets, Segments, Select, Sending, Separators, Shape, Sheet, Signal, Size, Slider, Span, Spinner,
        Split, Sql, Stack, Switch, Tab, Tabs, Text, TextInput, Theme, Time, UserFolder, Video, View, WebPage, WebView,
        Weight, Words, after, alert, answer, app_active, app_info, app_state, app_value, ask_for_review, asset,
        background, background_job, batch, before_close, cache_dir, close_window, component, confirm,
        copy_to_clipboard, cover, data_dir, dismiss, effect, element_ref, env, every, fetch_json, fetch_json_with,
        flag, flag_value, focus_handle, form, format, go, haptic, header_action, hide_keyboard, http, icons,
        invalidate, keep_screen_on, keep_splash_while, keyboard_visible, language, load_flags, locale,
        lock_orientation, main_thread, memo, mutation, mutation_async, native_module, next_frame, on_crash_report,
        on_frame, on_key, on_return, on_screen, open_app_settings, open_inspector, open_store, open_url, pick_date,
        pick_file, pick_photo, pick_time, play_sound, player, pop, pop_to_root, provide_context, push, query,
        query_async, query_data, query_options, query_with, read_asset, record_audio, reduced_motion, replace,
        right_to_left, routes, rpc, save_file, scroll_handle, set_form_words, set_query_data, set_theme,
        set_theme_mode, set_title, share, share_file, sheet, shortcut, shortcut_label, sign_in, sign_in_at, signal,
        sleep, socket, socket_bytes, socket_text, spawn, storage, stored, t, take_photo, text_scale, theme_mode,
        timestamp, try_use_context, update_required, use_context, ux, web_page, wide, window_size, window_title,
    };
}

/// The examples in the documentation and in the skill for coding agents run as
/// doctests, so they cannot fall behind the code. A block that cannot run says
/// why in its first line: `rust,ignore (needs the crate tokio)`.
#[cfg(doctest)]
mod documentation {
    macro_rules! pages {
        ($($name:ident: $path:literal,)*) => {
            $(#[doc = include_str!(concat!("../../../", $path))] struct $name;)*
        };
    }
    pages! {
        Skill: "skills/uxide/SKILL.md",
        Introduction: "docs/src/index.md",
        Start: "docs/src/start.md",
        FirstScreen: "docs/src/tutorial/1-first-screen.md",
        ChangingList: "docs/src/tutorial/2-list.md",
        TickOff: "docs/src/tutorial/3-tick-off.md",
        KeptList: "docs/src/tutorial/4-storage.md",
        SecondScreen: "docs/src/tutorial/5-second-screen.md",
        Look: "docs/src/tutorial/6-look.md",
        Components: "docs/src/guide/components.md",
        State: "docs/src/guide/state.md",
        Elements: "docs/src/guide/elements.md",
        FormsOfStructs: "docs/src/guide/forms.md",
        Controls: "docs/src/guide/controls.md",
        Motion: "docs/src/guide/motion.md",
        Canvas: "docs/src/guide/canvas.md",
        Gestures: "docs/src/guide/gestures.md",
        Scrolling: "docs/src/guide/scrolling.md",
        Keys: "docs/src/guide/keys.md",
        Inspector: "docs/src/guide/inspector.md",
        Conditions: "docs/src/guide/conditions.md",
        Navigation: "docs/src/guide/navigation.md",
        Wide: "docs/src/guide/wide.md",
        InWindow: "docs/src/guide/window.md",
        OnMac: "docs/src/guide/mac.md",
        OnLinux: "docs/src/guide/gtk.md",
        OnWindows: "docs/src/guide/windows.md",
        Targets: "docs/src/guide/targets.md",
        Data: "docs/src/guide/data.md",
        Server: "docs/src/guide/server.md",
        Sessions: "docs/src/guide/sessions.md",
        Async: "docs/src/guide/async.md",
        Network: "docs/src/guide/network.md",
        Theme: "docs/src/guide/theme.md",
        Device: "docs/src/guide/device.md",
        Files: "docs/src/guide/files.md",
        Pdf: "docs/src/guide/pdf.md",
        Push: "docs/src/guide/push.md",
        Permissions: "docs/src/guide/permissions.md",
        Location: "docs/src/guide/location.md",
        Splash: "docs/src/guide/splash.md",
        Variants: "docs/src/guide/variants.md",
        Analytics: "docs/src/guide/analytics.md",
        SignIn: "docs/src/guide/sign-in.md",
        Media: "docs/src/guide/media.md",
        AfterRelease: "docs/src/guide/after-release.md",
        Patches: "docs/src/guide/patches.md",
        WebPages: "docs/src/guide/web-view.md",
        Dates: "docs/src/guide/dates.md",
        Languages: "docs/src/guide/languages.md",
        React: "docs/src/guide/react.md",
        Differences: "docs/src/guide/differences.md",
        Expo: "docs/src/guide/expo.md",
        Database: "docs/src/guide/database.md",
        Accessibility: "docs/src/guide/accessibility.md",
        Native: "docs/src/guide/native.md",
        Modules: "docs/src/guide/modules.md",
        Testing: "docs/src/guide/testing.md",
        Commands: "docs/src/reference/commands.md",
        Architecture: "docs/src/contributing/architecture.md",
    }
}

type Root = Box<dyn FnOnce() -> Node>;

thread_local! {
    /// The root component handed to [`launch`], until a backend mounts it.
    static LAUNCHED: RefCell<Option<Root>> = const { RefCell::new(None) };
    /// What waits for the first screen, such as looking for a patch.
    static AFTER_LAUNCH: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
pub(crate) fn when_launched(run: impl FnOnce() + 'static) {
    AFTER_LAUNCH.with_borrow_mut(|all| all.push(Box::new(run)));
}

/// Starts the app with `root` as its only screen. Call it from the function
/// marked `#[uxide::main]`.
pub fn launch<V: IntoView>(root: impl FnOnce() -> V + 'static) {
    LAUNCHED.set(Some(Box::new(move || {
        inspect::connect();
        let screen = root().into_view();
        AFTER_LAUNCH.take().into_iter().for_each(|run| run());
        screen
    })));
}

/// Takes the root component passed to [`launch`], for a backend to mount.
pub fn take_launched() -> Option<Root> {
    LAUNCHED.take()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::headless::Headless;
    use crate::prelude::*;
    use crate::{Node, Prop, Scope};

    #[test]
    fn effect_runs_again_only_when_a_signal_it_read_changes() {
        let (a, b) = (signal(1), signal(10));
        let runs = Rc::new(Cell::new(0));
        let seen = Rc::new(Cell::new(0));
        effect({
            let (runs, seen) = (runs.clone(), seen.clone());
            move || {
                runs.set(runs.get() + 1);
                seen.set(a.get());
            }
        });
        assert_eq!((runs.get(), seen.get()), (1, 1));

        b.set(20); // not read by the effect
        assert_eq!(runs.get(), 1);

        a.set(2);
        assert_eq!((runs.get(), seen.get()), (2, 2));
    }

    #[test]
    fn dropping_a_scope_stops_its_effects() {
        let count = signal(0);
        let runs = Rc::new(Cell::new(0));
        let ((), scope) = Scope::run(|| {
            let runs = runs.clone();
            effect(move || {
                count.get();
                runs.set(runs.get() + 1);
            });
        });
        count.set(1);
        assert_eq!(runs.get(), 2);

        drop(scope);
        count.set(2);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn the_ux_macro_builds_the_described_tree() {
        let node = ux! {
            View {
                padding: 24,
                gap: 16,
                Text { font_size: 24, "Hello" }
                ScrollView { "plain text child" }
                Button { on_click: || {}, "Tap" }
            }
        }
        .into_view();

        let Node::View(root) = node else { panic!("root is a View") };
        assert_eq!((root.padding.all, root.gap, root.children.len()), (24.0, 16.0, 3));
        let Node::Text(title) = &root.children[0] else { panic!("first child is a Text") };
        assert_eq!(title.font_size, Some(24.0));
        assert!(matches!(&title.content, Prop::Static(text) if text == "Hello"));
        let Node::ScrollView(scroll) = &root.children[1] else { panic!("second child scrolls") };
        assert!(matches!(&scroll.children[0], Node::Text(_)));
        let Node::Button(button) = &root.children[2] else { panic!("third child is a Button") };
        assert!(button.on_click.is_some());
    }

    #[component]
    fn Counter() -> impl IntoView {
        let count = signal(0);
        ux! {
            View {
                Text { "Fixed" }
                Text { "Count: {count}" }
                Button { on_click: move || count.update(|n| *n += 1), "Add" }
                Button { on_click: move || count.set(0), "Reset to {{0}}" }
            }
        }
    }

    #[test]
    fn a_button_is_found_by_its_label_when_several_have_the_same_text() {
        let chosen = signal("nothing");
        let app = Headless::mount(move || {
            ux! {
                View {
                    Button { on_click: move || chosen.set("tea"), label: "Remove tea", "Remove" }
                    Button { on_click: move || chosen.set("milk"), label: "Remove milk", "Remove" }
                }
            }
        });
        assert!(app.click("Remove milk"));
        assert_eq!(chosen.get(), "milk");
        assert!(app.click("Remove"));
        assert_eq!(chosen.get(), "tea");
    }

    #[test]
    fn a_part_of_a_text_is_a_link_and_what_is_beside_it_belongs_to_the_row() {
        #[component]
        fn Message() -> impl IntoView {
            let (people, rows) = (signal(0), signal(0));
            ux! {
                View {
                    Row {
                        on_click: move || rows.update(|rows| *rows += 1),
                        Text {
                            spans: [
                                "Ask ".into(),
                                Span::new("@ada").bold().on_click(move || people.update(|people| *people += 1)),
                                " or read ".into(),
                                Span::link("the guide", "https://example.com/guide"),
                            ],
                        }
                    }
                    Text { "{people} people, {rows} rows" }
                }
            }
        }
        let app = Headless::mount(Message);
        assert_eq!(app.texts(), ["Ask @ada or read the guide", "0 people, 0 rows"]);
        assert!(app.click("@ada"));
        assert!(app.click("the guide"));
        assert_eq!(app.opened_urls(), ["https://example.com/guide"]);
        assert!(app.click("Ask @ada or read the guide"));
        assert_eq!(app.texts()[1], "1 people, 1 rows");
        assert!(!app.click("or read"), "a part without `on_click` is no link");
    }

    #[test]
    fn a_link_that_comes_later_works_with_what_is_known_then() {
        #[component]
        fn Agree() -> impl IntoView {
            let (version, opened) = (signal(0), signal(0));
            ux! {
                View {
                    Text {
                        spans: move || match version.get() {
                            0 => vec![Span::new("Loading")],
                            now => vec!["I accept ".into(), Span::new("the terms").on_click(move || opened.set(now))],
                        },
                    }
                    Button { on_click: move || version.update(|version| *version += 1), "Next" }
                    Text { "Opened {opened}" }
                }
            }
        }
        let app = Headless::mount(Agree);
        assert!(!app.click("the terms"));
        app.click("Next");
        app.click("Next");
        assert!(app.click("the terms"));
        assert!(app.texts().contains(&"Opened 2".into()));
    }

    #[test]
    fn parts_are_equal_when_they_look_the_same_and_run_the_same_closure() {
        let link = Span::new("a").on_click(|| {});
        assert_eq!(link, link.clone());
        assert_ne!(link, Span::new("a").on_click(|| {}));
        assert_ne!(link, Span::new("a"));
        assert_eq!(Span::new("a").bold(), Span::new("a").bold());
    }

    #[test]
    fn a_click_updates_only_the_text_bound_to_the_signal() {
        let runs = Rc::new(Cell::new(0));
        let app = Headless::mount({
            let runs = runs.clone();
            move || {
                runs.set(runs.get() + 1);
                Counter()
            }
        });
        assert_eq!(app.texts(), ["Fixed", "Count: 0"]);
        assert_eq!(app.buttons(), ["Add", "Reset to {0}"]);

        assert!(app.click("Add"));
        assert!(app.click("Add"));
        assert_eq!(app.texts(), ["Fixed", "Count: 2"]);
        // The fixed text was written once, at mount; the bound one once per change.
        assert_eq!(app.text_writes(), [1, 3]);
        // The component itself never ran again.
        assert_eq!(runs.get(), 1);

        assert!(app.click("Reset to {0}"));
        assert_eq!(app.texts(), ["Fixed", "Count: 0"]);
        assert!(!app.click("Missing"));
    }

    #[component]
    fn Greeting(name: String, excited: bool) -> impl IntoView {
        let mark = if excited { "!" } else { "." };
        ux! { Text { "Hello, {name}{mark}" } }
    }

    #[test]
    fn components_take_properties_and_nest() {
        let app = Headless::mount(|| {
            ux! {
                View {
                    Greeting { name: "Rust", excited: true }
                    { Greeting(GreetingProps { name: "you".into(), excited: false }) }
                    Counter {}
                }
            }
        });
        assert_eq!(app.texts(), ["Hello, Rust!", "Hello, you.", "Fixed", "Count: 0"]);
    }

    #[component]
    fn Dynamic() -> impl IntoView {
        let count = signal(0);
        ux! {
            View {
                Row {
                    Button { on_click: move || count.update(|n| *n += 1), "Add" }
                    Button { on_click: move || count.set(0), "Reset" }
                }
                if count.get() >= 3 {
                    Text { "Big: {count}" }
                } else if count.get() == 0 {
                    "Empty"
                } else {
                    Text { "Small" }
                }
                for n in 1..=count.get() {
                    Text { "Row {n}" }
                }
            }
        }
    }

    #[test]
    fn if_swaps_only_when_the_condition_flips() {
        let app = Headless::mount(Dynamic);
        assert_eq!(app.texts(), ["Empty"]);
        // Regions, in order: the `if`, its nested `else if`, the `for`.
        assert_eq!(app.region_swaps(), [1, 1, 1]);

        app.click("Add");
        assert_eq!(app.texts(), ["Small", "Row 1"]);
        assert_eq!(app.region_swaps(), [1, 2, 2]);

        // Still "small": neither `if` swaps, only the list grows.
        app.click("Add");
        assert_eq!(app.texts(), ["Small", "Row 1", "Row 2"]);
        assert_eq!(app.region_swaps(), [1, 2, 3]);

        // Crossing 3 flips the outer `if`; its text is bound to the count.
        app.click("Add");
        assert_eq!(app.texts(), ["Big: 3", "Row 1", "Row 2", "Row 3"]);
        app.click("Add");
        assert_eq!(app.texts()[0], "Big: 4");
        assert_eq!(app.region_swaps(), [2, 5]);

        app.click("Reset");
        assert_eq!(app.texts(), ["Empty"]);
    }

    #[component]
    fn Card(title: String, children: Children) -> impl IntoView {
        ux! {
            View {
                padding: 12,
                background: Color::Surface,
                Text { bold: true, "{title}" }
                { children }
            }
        }
    }

    #[test]
    fn components_receive_nested_elements_as_children() {
        let on = signal(false);
        let app = Headless::mount(move || {
            ux! {
                Card {
                    title: "Settings",
                    Text { "First" }
                    if on.get() { Text { "Shown when on" } }
                    Switch { value: on }
                }
            }
        });
        assert_eq!(app.texts(), ["Settings", "First"]);
        assert!(app.toggle(0));
        assert_eq!(app.texts(), ["Settings", "First", "Shown when on"]);
    }

    #[test]
    fn a_form_validates_through_reactive_properties() {
        let app = Headless::mount(|| {
            let name = signal(String::new());
            let greeting = signal(None::<String>);
            let valid = memo(move || name.with(|name| name.trim().len() >= 2));
            ux! {
                View {
                    TextInput {
                        value: name,
                        placeholder: "Name",
                        on_submit: move || greeting.set(Some(name.get())),
                    }
                    Text {
                        color: move || if valid.get() { Color::Success } else { Color::Danger },
                        text: move || if valid.get() { "Looks good".to_string() } else { "Too short".to_string() },
                    }
                    Button {
                        disabled: move || !valid.get(),
                        on_click: move || greeting.set(Some(name.get())),
                        "Save"
                    }
                    if let Some(name) = greeting.get() {
                        Text { "Hello, {name}!" }
                    } else {
                        Text { "Nobody yet" }
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["Too short", "Nobody yet"]);
        assert_eq!(app.is_disabled("Save"), Some(true));
        assert!(!app.click("Save"));

        assert!(app.type_text("Name", "Ada"));
        assert_eq!(app.texts(), ["Looks good", "Nobody yet"]);
        assert_eq!(app.is_disabled("Save"), Some(false));

        // Still valid after more typing: the memo keeps the text from rewriting.
        app.type_text("Name", "Ada L");
        assert_eq!(app.text_writes()[0], 2);

        assert!(app.click("Save"));
        assert_eq!(app.texts(), ["Looks good", "Hello, Ada L!"]);
        assert!(app.submit("Name"));
    }

    #[derive(Clone, PartialEq, uxv::Uxv)]
    struct Post {
        id: u32,
        title: String,
    }

    #[component]
    fn Posts() -> impl IntoView {
        let posts = fetch_json::<Vec<Post>>("https://example.test/posts");
        ux! {
            Stack {
                title: "Posts",
                Button { on_click: move || posts.reload(), "Reload" }
                match posts.get() {
                    Load::Loading => { Spinner {} "Loading" }
                    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                    Load::Ready(posts) => {
                        for post in posts {
                            View {
                                on_click: move || {
                                    let id = post.id;
                                    push("Post", move || ux! { Text { "Post number {id}" } })
                                },
                                Text { text: post.title.clone() }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn network_data_moves_through_loading_ready_and_failed() {
        let app = Headless::mount(Posts);
        let url = "https://example.test/posts";
        assert_eq!(app.texts(), ["Loading"]);
        assert_eq!(app.pending_requests(), [url]);

        assert!(app.respond(url, Ok((200, r#"[{"id":1,"title":"One"},{"id":2,"title":"Two"}]"#))));
        assert_eq!(app.texts(), ["One", "Two"]);

        app.click("Reload");
        assert_eq!(app.texts(), ["Loading"]);
        app.respond(url, Err("No connection"));
        assert_eq!(app.texts(), ["No connection"]);

        app.click("Reload");
        app.respond(url, Ok((500, "")));
        assert_eq!(app.texts(), ["The server answered 500"]);
    }

    #[test]
    fn tapping_a_row_pushes_a_screen_and_back_returns() {
        let app = Headless::mount(Posts);
        app.respond("https://example.test/posts", Ok((200, r#"[{"id":7,"title":"Seven"}]"#)));
        assert!(app.tap("Seven"));
        assert_eq!(app.pushed_titles(), ["Post"]);
        assert_eq!(app.texts(), ["Post number 7"]);

        assert!(app.back());
        assert_eq!(app.texts(), ["Seven"]);
    }

    #[test]
    fn what_a_task_creates_after_waiting_goes_with_its_screen() {
        let (shown, source) = (signal(true), signal(0));
        let (ran, ticks) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let app = Headless::mount({
            let (ran, ticks) = (ran.clone(), ticks.clone());
            move || {
                ux! {
                    if shown.get() {
                        View {
                            {
                                let (ran, ticks) = (ran.clone(), ticks.clone());
                                spawn(async move {
                                    sleep(10).await;
                                    effect(move || {
                                        source.get();
                                        ran.set(ran.get() + 1);
                                    });
                                    spawn(async move {
                                        loop {
                                            sleep(10).await;
                                            ticks.set(ticks.get() + 1);
                                        }
                                    });
                                });
                                Text::new().text("on")
                            }
                        }
                    }
                }
            }
        });
        app.advance(10);
        app.advance(10);
        source.set(1);
        assert_eq!((ran.get(), ticks.get()), (2, 1));
        shown.set(false);
        source.set(2);
        app.advance(50);
        assert_eq!((ran.get(), ticks.get()), (2, 1));
    }

    #[test]
    fn what_a_handler_creates_after_waiting_stays() {
        let made = signal(None::<Signal<i32>>);
        let app = Headless::mount(move || {
            ux! {
                Button {
                    on_click: async move || {
                        sleep(10).await;
                        made.set(Some(signal(7)));
                    },
                    "Make"
                }
            }
        });
        app.click("Make");
        app.advance(10);
        assert_eq!(made.get().unwrap().get(), 7);
    }

    #[test]
    fn a_task_that_starts_others_all_the_time_forgets_those_that_ended() {
        let count = signal(0);
        let app = Headless::mount(move || {
            spawn(async move {
                loop {
                    sleep(1).await;
                    spawn(async move { count.update(|count| *count += 1) });
                }
            });
            ux! { Text { "{count}" } }
        });
        for _ in 0..500 {
            app.advance(1);
        }
        assert_eq!(app.texts(), ["500"]);
    }

    #[test]
    fn a_thread_can_end_with_an_effect_that_wakes_a_task() {
        /// Such as the end of a channel, which its reader hears of.
        struct Wakes(std::task::Waker);
        impl Drop for Wakes {
            fn drop(&mut self) {
                self.0.wake_by_ref();
            }
        }
        // An abort here ends all tests.
        let ended = std::thread::spawn(|| {
            let app = Headless::mount(|| ux! { Text { "a" } });
            crate::tasks::start(std::future::poll_fn(|polling| {
                let wakes = Wakes(polling.waker().clone());
                effect(move || {
                    let _ = &wakes;
                });
                std::task::Poll::<()>::Pending
            }));
            drop(app);
        });
        assert!(ended.join().is_ok());
    }

    #[test]
    fn a_late_answer_for_a_removed_screen_is_ignored() {
        let app = Headless::mount(|| ux! { Stack { Button { on_click: || push("Posts", Posts), "Open" } } });
        app.click("Open");
        assert_eq!(app.pending_requests().len(), 1);
        app.back();
        assert!(app.respond("https://example.test/posts", Ok((200, "[]"))));
        assert!(app.errors().is_empty());
    }

    #[test]
    fn a_list_reuses_its_rows_while_scrolling() {
        let built = Rc::new(Cell::new(0));
        let app = Headless::mount({
            let built = built.clone();
            move || {
                let items = signal((0..1000).map(|n| format!("Item {n}")).collect::<Vec<_>>());
                let picked = signal(None::<usize>);
                ux! {
                    View {
                        if let Some(index) = picked.get() { Text { "Picked {index}" } }
                        List {
                            count: move || items.with(Vec::len),
                            row: move |index: Signal<usize>| {
                                built.set(built.get() + 1);
                                ux! {
                                    Text { text: move || items.with(|items| items[index.get()].clone()) }
                                }
                            },
                            on_select: move |index| picked.set(Some(index)),
                        }
                    }
                }
            }
        });
        assert_eq!(app.list_counts(), [1000]);
        assert_eq!(app.texts(), ["Item 0", "Item 1", "Item 2", "Item 3", "Item 4"]);

        app.scroll_list_to(500);
        assert_eq!(app.texts()[0], "Item 500");
        // A thousand items, but only as many rows as fit on screen were built.
        assert_eq!(built.get(), 5);

        assert!(app.select_row(502));
        assert_eq!(app.texts()[0], "Picked 502");
    }

    #[test]
    fn a_panic_in_a_handler_is_shown_instead_of_closing_the_app() {
        let app = Headless::mount(|| {
            let count = signal(0);
            ux! {
                View {
                    Text { "Count: {count}" }
                    Button { on_click: || panic!("boom"), "Break" }
                    Button { on_click: move || count.update(|n| *n += 1), "Add" }
                }
            }
        });
        app.click("Break");
        assert_eq!(app.errors().len(), 1);
        assert!(app.errors()[0].contains("boom"));

        // The app keeps working afterwards.
        app.click("Add");
        assert_eq!(app.texts(), ["Count: 1"]);
    }

    #[test]
    fn batch_runs_each_effect_once() {
        let (first, last) = (signal("Ada".to_string()), signal("Lovelace".to_string()));
        let app = Headless::mount(move || {
            ux! {
                View {
                    Text { "{first} {last}" }
                    Button {
                        on_click: move || {
                            batch(|| {
                                first.set("Grace".to_string());
                                last.set("Hopper".to_string());
                            })
                        },
                        "Rename"
                    }
                }
            }
        });
        app.click("Rename");
        assert_eq!(app.texts(), ["Grace Hopper"]);
        // Written at mount and once for both changes together.
        assert_eq!(app.text_writes(), [2]);
    }

    #[derive(uxv::Uxv)]
    struct NewPost {
        title: String,
    }

    #[test]
    fn a_post_request_sends_json_and_decodes_the_answer() {
        let app = Headless::mount(|| {
            let saved = signal(None::<Result<Post, String>>);
            ux! {
                View {
                    Button {
                        on_click: move || {
                            Request::post("https://example.test/posts")
                                .header("Authorization", "Bearer token")
                                .json(&NewPost { title: "Hello".into() })
                                .send_json(move |result| saved.set(Some(result)));
                        },
                        "Save"
                    }
                    match saved.get() {
                        None => { Text { "Not saved" } }
                        Some(Ok(post)) => { Text { text: format!("Saved as {}", post.id) } }
                        Some(Err(error)) => { Text { "{error}" } }
                    }
                }
            }
        });
        app.click("Save");
        let sent = app.sent_requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, "POST");
        assert_eq!(sent[0].body.as_deref(), Some(br#"{"title":"Hello"}"#.as_slice()));
        assert!(sent[0].headers.contains(&("Authorization".to_string(), "Bearer token".to_string())));
        assert!(sent[0].headers.contains(&("Content-Type".to_string(), "application/json".to_string())));

        app.respond("https://example.test/posts", Ok((201, r#"{"id": 101, "title": "Hello"}"#)));
        assert_eq!(app.texts(), ["Saved as 101"]);
    }

    #[test]
    fn confirm_runs_its_action_only_when_confirmed() {
        let app = Headless::mount(|| {
            let items = signal(3);
            ux! {
                View {
                    Text { "Items: {items}" }
                    Button {
                        on_click: move || confirm("Delete all?", "This cannot be undone.", move || items.set(0)),
                        "Delete"
                    }
                    Button { on_click: || alert("Saved", "All good."), "Info" }
                }
            }
        });
        app.click("Delete");
        assert_eq!(app.dialogs(), ["Delete all?: This cannot be undone."]);
        assert!(app.answer_dialog(false));
        assert_eq!(app.texts(), ["Items: 3"]);

        app.click("Delete");
        assert!(app.answer_dialog(true));
        assert_eq!(app.texts(), ["Items: 0"]);

        app.click("Info");
        assert_eq!(app.dialogs(), ["Saved: All good."]);
        assert!(app.answer_dialog(true));
        assert!(app.dialogs().is_empty());
    }

    /// Stands for one version of an app's code: `label` is what changes.
    fn versioned(label: &'static str) -> impl FnOnce() -> crate::View {
        move || {
            let count = signal(0);
            let name = signal(String::new());
            // A type from outside the standard library and the framework
            // stands in for a type the app defines.
            let draft = signal(uxv::json!(0));
            ux! {
                View {
                    Text { "{label}: {count}" }
                    Text { text: move || format!("words: {}", draft.get()) }
                    TextInput { value: name, placeholder: "Name" }
                    Text { "Hello, {name}" }
                    Button {
                        on_click: move || {
                            count.update(|n| *n += 1);
                            draft.update(|draft| *draft = uxv::json!(draft.as_number::<i64>().unwrap_or(0) + 10));
                        },
                        "Add"
                    }
                }
            }
        }
    }

    #[test]
    fn a_hot_reload_keeps_state_of_standard_types_and_resets_app_types() {
        let mut app = Headless::mount(versioned("Count"));
        app.click("Add");
        app.click("Add");
        app.type_text("Name", "Ada");
        assert_eq!(app.texts(), ["Count: 2", "words: 20", "Hello, Ada"]);

        // "Edit the code": a new version of the component replaces the old one.
        let outcome = app.reload(versioned("Total"));
        assert_eq!(app.texts(), ["Total: 2", "words: 0", "Hello, Ada"]);
        // The count and the name survive. The draft is a type defined by the
        // app, whose shape could have changed, so it starts fresh.
        assert_eq!(outcome, crate::hot::Outcome { kept: 2, dropped: 1 });

        // The kept state is live: the new version's handlers change it.
        app.click("Add");
        assert_eq!(app.texts()[0], "Total: 3");
    }

    /// Three screens deep, with a text field at the end. `word` is the code that
    /// changes.
    fn deep(word: &'static str) -> impl FnOnce() -> Node {
        #[component]
        fn Note(word: &'static str) -> impl IntoView {
            let text = signal(String::new());
            ux! { View { Text { "{word} 7" } TextInput { value: text, placeholder: "Text" } Text { text: text } } }
        }
        move || {
            routes(
                || Page::Home,
                move |target| match target {
                    Page::Orders => push("Orders", move || ux! { Text { "{word}s" } }),
                    Page::Order { .. } => push("Order", move || ux! { Note { word } }),
                    _ => {}
                },
            );
            ux! { Stack { title: "Home", Text { "Home" } } }.into_view()
        }
    }

    #[test]
    fn a_hot_reload_opens_the_screens_again_with_what_was_typed() {
        let mut app = Headless::mount(deep("Order"));
        go(Page::Orders);
        go(Page::Order { id: 7 });
        app.type_text("Text", "two apples");
        app.reload(deep("Purchase"));
        assert_eq!(app.texts(), ["Purchase 7", "two apples"]);
        pop();
        assert_eq!(app.texts(), ["Purchases"]);
        pop();
        assert_eq!(app.texts(), ["Home"]);
    }

    /// A type of the app that can be written, and a signal that has no name.
    fn basket(word: &'static str) -> impl FnOnce() -> Node {
        #[derive(Clone, Debug, uxv::Uxv)]
        struct Item {
            name: String,
            count: u32,
        }
        #[component]
        fn Basket(word: &'static str) -> impl IntoView {
            let items = signal(vec![Item { name: "Tea".into(), count: 1 }]);
            let total = memo(move || items.with(|items| items.iter().map(|item| item.count).sum::<u32>()));
            let global = crate::global_signal(None::<String>);
            // Text from the code itself, which nobody owns.
            let chosen = signal(Some("one"));
            ux! {
                View {
                    Button {
                        on_click: move || {
                            items.update(|items| items[0].count += 1);
                            global.set(Some("noted".into()));
                            chosen.set(Some("two"));
                        },
                        "Add"
                    }
                    Text { "{word}: {total}" }
                    Text { text: move || items.with(|items| items[0].name.clone()) }
                    Text { text: move || format!("{:?} {:?}", global.get(), chosen.get()) }
                }
            }
        }
        move || ux! { Basket { word } }.into_view()
    }

    #[test]
    fn a_hot_reload_keeps_a_type_of_the_app_that_can_be_written() {
        let mut app = Headless::mount(basket("Items"));
        app.click("Add");
        app.reload(basket("Pieces"));
        assert_eq!(app.texts(), ["Pieces: 2", "Tea", "Some(\"noted\") Some(\"two\")"]);
    }

    #[test]
    fn a_page_that_loads_again_takes_over_the_state() {
        let app = Headless::mount(basket("Items"));
        app.click("Add");
        let saved = crate::hot::save();
        drop(app);
        // A page that loads has no router yet.
        crate::router::reset();
        assert!(crate::hot::resume(&saved).is_some());
        let app = Headless::mount(basket("Pieces"));
        assert_eq!(app.texts(), ["Pieces: 2", "Tea", "Some(\"noted\") Some(\"two\")"]);
        let outcome = crate::hot::end();
        assert!(outcome.kept >= 3, "{outcome:?}");
        // The kept state is live.
        app.click("Add");
        assert_eq!(app.texts()[0], "Pieces: 3");
    }

    #[test]
    fn a_page_that_loads_again_opens_all_its_screens() {
        let app = Headless::mount(deep("Order"));
        go(Page::Orders);
        go(Page::Order { id: 7 });
        app.type_text("Text", "two apples");
        let saved = crate::hot::save();
        drop(app);
        crate::router::reset();
        assert!(crate::hot::resume(&saved).is_some());
        let app = Headless::mount(deep("Purchase"));
        crate::router::restore();
        crate::hot::end();
        assert_eq!(app.texts(), ["Purchase 7", "two apples"]);
        pop();
        assert_eq!(app.texts(), ["Purchases"]);
        assert!(crate::hot::resume("nonsense").is_none());
    }

    #[test]
    fn a_switch_shows_what_is_saved_and_goes_back_until_it_is() {
        let (saved, asked, refuses) = (signal(false), signal(Vec::new()), signal(true));
        let app = Headless::mount(move || {
            let change = move |wanted| {
                asked.update(|asked: &mut Vec<bool>| asked.push(wanted));
                if !refuses.get() {
                    saved.set(wanted);
                }
            };
            ux! {
                View {
                    Switch { checked: move || saved.get(), on_change: change }
                    Checkbox { checked: saved, on_change: change, "Box" }
                }
            }
        });
        let shown = || app.native_data("Checkbox").unwrap()["checked"].clone();
        let asked = || {
            let all = asked.get();
            asked.set(Vec::new());
            all
        };
        app.toggle(0);
        app.click("Box");
        assert_eq!((asked(), shown()), (vec![true, true], false.into()));
        // It is back at "off", so the next click asks for "on" again.
        refuses.set(false);
        app.toggle(0);
        assert_eq!((asked(), saved.get(), shown()), (vec![true], true, true.into()));
        // What the app changes is nobody's wish.
        saved.set(false);
        saved.set(true);
        assert_eq!(asked(), Vec::<bool>::new());
        app.click("Box");
        assert_eq!((asked(), saved.get()), (vec![false], false));
    }

    #[test]
    fn a_switch_with_a_signal_tells_only_what_the_user_changes() {
        let (on, told) = (signal(false), signal(0));
        let app = Headless::mount(move || {
            ux! { Switch { value: on, on_change: move |_| told.update(|told| *told += 1) } }
        });
        app.toggle(0);
        assert_eq!((on.get(), told.get()), (true, 1));
        on.set(false);
        assert_eq!(told.get(), 1);
        app.toggle(0);
        assert_eq!((on.get(), told.get()), (true, 2));
    }

    #[test]
    fn a_signal_whose_type_changed_starts_fresh_after_a_reload() {
        let mut app = Headless::mount(|| {
            let value = signal(7_i32);
            ux! { Text { "{value}" } }
        });
        let outcome = app.reload(|| {
            let value = signal("seven".to_string());
            ux! { Text { "{value}" } }
        });
        assert_eq!(app.texts(), ["seven"]);
        assert_eq!(outcome, crate::hot::Outcome { kept: 0, dropped: 1 });
    }

    #[derive(Clone)]
    struct Session {
        user: Signal<String>,
    }

    #[component]
    fn Badge() -> impl IntoView {
        // Reads what a component far above provided.
        let user = use_context::<Session>().user;
        ux! {
            View {
                Text { "Signed in as {user}" }
                Button { on_click: move || push("Profile", Profile), "Open profile" }
            }
        }
    }

    #[component]
    fn Profile() -> impl IntoView {
        let user = use_context::<Session>().user;
        ux! { Button { on_click: move || user.set("Grace".to_string()), "Rename" } }
    }

    #[component]
    fn Shell() -> impl IntoView {
        provide_context(Session { user: signal("Ada".to_string()) });
        let show = signal(true);
        ux! {
            Stack {
                if show.get() { Badge {} }
            }
        }
    }

    #[test]
    fn context_reaches_nested_components_conditions_and_pushed_screens() {
        let app = Headless::mount(|| {
            ux! {
                View {
                    Shell {}
                }
            }
        });
        assert_eq!(app.texts(), ["Signed in as Ada"]);

        // The pushed screen was built from a handler, long after `Shell` ran.
        app.click("Open profile");
        app.click("Rename");
        app.back();
        assert_eq!(app.texts(), ["Signed in as Grace"]);
    }

    #[test]
    fn context_does_not_leak_out_of_the_component_that_provided_it() {
        #[component]
        fn Provider() -> impl IntoView {
            provide_context(7_u32);
            ux! { Text { "inside" } }
        }
        let app = Headless::mount(|| {
            let inside = Provider();
            let outside = try_use_context::<u32>();
            ux! { View { { inside } Text { text: format!("outside sees {outside:?}") } } }
        });
        assert_eq!(app.texts(), ["inside", "outside sees None"]);
    }

    #[component]
    fn PostTitles(label: String) -> impl IntoView {
        let posts = query::<Vec<Post>>("posts", || Request::get("/posts"));
        ux! {
            View {
                match posts.get() {
                    Load::Loading => { Text { "{label}: loading" } }
                    Load::Failed(error) => { Text { "{label}: {error}" } }
                    Load::Ready(posts) => { Text { text: format!("{label}: {} posts", posts.len()) } }
                }
            }
        }
    }

    #[test]
    fn the_headers_of_the_app_go_only_to_its_own_server() {
        http::set_base_url("https://api.test/v1");
        http::set_header("Authorization", Some("Bearer t0ken"));
        let app = Headless::mount(|| {
            for url in [
                "/posts",
                "https://API.test/other",
                "https://api.test.evil.com/",
                "http://api.test/",
                "https://x.test?a=https://api.test",
            ] {
                http::get(url, |_| {});
            }
            ""
        });
        let has_token: Vec<_> = app.sent_requests().iter().map(|request| !request.headers.is_empty()).collect();
        assert_eq!(has_token, [true, true, false, false, false]);
        http::set_base_url("");
        http::set_header("Authorization", None);
    }

    #[test]
    fn queries_with_one_key_share_a_request_and_its_cached_answer() {
        http::set_base_url("https://api.test");
        http::set_header("Authorization", Some("Bearer t0ken"));
        let app = Headless::mount(|| {
            let add = mutation(|title: &String| Request::post("/posts").json(&NewPost { title: title.clone() }));
            ux! {
                Stack {
                    PostTitles { label: "A" }
                    PostTitles { label: "B" }
                    Button { on_click: || push("Later", || ux! { PostTitles { label: "C" } }), "Open later" }
                    Button {
                        disabled: move || add.pending(),
                        on_click: move || add.run_then("New".to_string(), |_: Post| invalidate("posts")),
                        "Add"
                    }
                    if let Some(error) = add.error() { Text { "{error}" } }
                }
            }
        });
        // Two queries, one request, sent to the base address with the header.
        assert_eq!(app.texts(), ["A: loading", "B: loading"]);
        assert_eq!(app.pending_requests(), ["https://api.test/posts"]);
        assert!(app.sent_requests()[0].headers.contains(&("Authorization".to_string(), "Bearer t0ken".to_string())));

        app.respond("https://api.test/posts", Ok((200, r#"[{"id":1,"title":"One"}]"#)));
        assert_eq!(app.texts(), ["A: 1 posts", "B: 1 posts"]);

        // A screen opened later shows the cached answer at once, then refreshes.
        app.click("Open later");
        assert_eq!(app.texts(), ["C: 1 posts"]);
        assert_eq!(app.pending_requests().len(), 1);
        app.respond("https://api.test/posts", Ok((200, r#"[{"id":1,"title":"One"},{"id":2,"title":"Two"}]"#)));
        assert_eq!(app.texts(), ["C: 2 posts"]);
        app.back();
        assert_eq!(app.texts(), ["A: 2 posts", "B: 2 posts"]);

        // A mutation disables its button while it runs, then refreshes the list.
        app.click("Add");
        assert_eq!(app.is_disabled("Add"), Some(true));
        app.respond("https://api.test/posts", Ok((201, r#"{"id":3,"title":"New"}"#)));
        assert_eq!(app.is_disabled("Add"), Some(false));
        assert_eq!(app.pending_requests(), ["https://api.test/posts"]);
        app.respond("https://api.test/posts", Ok((200, "[]")));
        assert_eq!(app.texts(), ["A: 0 posts", "B: 0 posts"]);

        // A failed mutation reports why and frees the button.
        app.click("Add");
        app.respond("https://api.test/posts", Err("No connection"));
        assert_eq!(app.texts(), ["A: 0 posts", "B: 0 posts", "No connection"]);
        assert_eq!(app.is_disabled("Add"), Some(false));
    }

    #[test]
    fn a_query_follows_its_key() {
        let app = Headless::mount(|| {
            let id = signal(1);
            let post = query_with::<Post>(
                move || format!("post/{}", id.get()),
                QueryOptions::new(),
                move || Request::get(format!("https://api.test/posts/{}", id.get())),
            );
            ux! {
                View {
                    Button { on_click: move || id.set(2), "Next" }
                    Button { on_click: move || id.set(1), "Previous" }
                    match post.get() {
                        Load::Ready(post) => { Text { text: post.title } }
                        _ => { Text { "…" } }
                    }
                }
            }
        });
        app.respond("https://api.test/posts/1", Ok((200, r#"{"id":1,"title":"One"}"#)));
        assert_eq!(app.texts(), ["One"]);
        app.click("Next");
        assert_eq!(app.texts(), ["…"]);
        app.respond("https://api.test/posts/2", Ok((200, r#"{"id":2,"title":"Two"}"#)));
        assert_eq!(app.texts(), ["Two"]);
        // Going back shows the cached post immediately.
        app.click("Previous");
        assert_eq!(app.texts(), ["One"]);
    }

    #[test]
    fn a_sheet_covers_the_screen_until_it_is_dismissed() {
        let app = Headless::mount(|| {
            let picked = signal("none".to_string());
            ux! {
                View {
                    Text { "Picked: {picked}" }
                    Button {
                        on_click: move || sheet(move || ux! {
                            View {
                                Text { "Choose one" }
                                Button {
                                    on_click: move || {
                                        picked.set("tea".to_string());
                                        dismiss();
                                    },
                                    "Tea"
                                }
                            }
                        }),
                        "Choose"
                    }
                }
            }
        });
        app.click("Choose");
        assert_eq!((app.sheets(), app.texts()), (1, vec!["Choose one".to_string()]));
        app.click("Tea");
        assert_eq!((app.sheets(), app.texts()), (0, vec!["Picked: tea".to_string()]));
    }

    #[test]
    fn timers_fire_as_time_passes_and_stop_with_their_screen() {
        let ticks = Rc::new(Cell::new(0));
        let app = Headless::mount({
            let ticks = ticks.clone();
            move || {
                let done = signal(false);
                after(500, move || done.set(true));
                ux! {
                    Stack {
                        Text { text: move || format!("done: {}", done.get()) }
                        Button {
                            on_click: move || {
                                let ticks = ticks.clone();
                                push("Clock", move || {
                                    every(1000, move || ticks.set(ticks.get() + 1));
                                    ux! { Text { "ticking" } }
                                });
                            },
                            "Open clock"
                        }
                    }
                }
            }
        });
        app.advance(499);
        assert_eq!(app.texts(), ["done: false"]);
        app.advance(1);
        assert_eq!(app.texts(), ["done: true"]);

        app.click("Open clock");
        app.advance(3500);
        assert_eq!(ticks.get(), 3);
        app.back();
        app.advance(5000);
        assert_eq!(ticks.get(), 3);
    }

    #[test]
    fn the_theme_and_its_mode_are_reactive() {
        let app = Headless::mount(|| {
            ux! {
                View {
                    Text { text: || format!("mode: {:?}", theme_mode()) }
                    Text { text: || format!("themed accent: {}", crate::theme().colors_of(Color::Accent).is_some()) }
                    Button { on_click: || set_theme_mode(Mode::Dark), "Dark" }
                    Button {
                        on_click: || {
                            set_theme(
                                Theme::new()
                                    .color(Color::Accent, 0x1F5FBF, 0x7FB0FF)
                                    .custom("ink", 0x14213D, 0xE8ECF4)
                                    .font("Inter"),
                            )
                        },
                        "Brand"
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["mode: System", "themed accent: false"]);
        app.click("Dark");
        app.click("Brand");
        assert_eq!(app.texts(), ["mode: Dark", "themed accent: true"]);
        let theme = crate::theme();
        assert_eq!(theme.colors_of(Color::Custom("ink")), Some(((0x14, 0x21, 0x3D), (0xE8, 0xEC, 0xF4))));
        assert_eq!(theme.font_family(), Some("Inter"));
    }

    #[test]
    fn replace_swaps_the_whole_stack_and_layout_properties_reach_the_tree() {
        let app = Headless::mount(|| {
            ux! {
                Stack {
                    hide_header: true,
                    Button { on_click: || replace("Home", || ux! { Text { "signed in" } }), "Sign in" }
                }
            }
        });
        app.click("Sign in");
        assert_eq!(app.texts(), ["signed in"]);
        assert!(!app.back());

        let node = ux! {
            Row {
                gap: 8,
                justify: Justify::SpaceBetween,
                border: 1,
                border_color: Color::Separator,
                Icon { path: icons::CHECK, size: 16, color: Color::Success }
                Text { grow: 1, weight: Weight::Semibold, line_height: 22, "Saved" }
                TextInput {
                    keyboard: Keyboard::Email,
                    content: ContentType::Email,
                    plain: true,
                    width: 120,
                    label: "Email",
                }
                View { width: 40, height: 40, opacity: 0.5 }
            }
        }
        .into_view();
        let Node::Row(row) = node else { panic!("a row") };
        assert_eq!((row.justify, row.border, row.children.len()), (Justify::SpaceBetween, 1.0, 4));
        let Node::Text(text) = &row.children[1] else { panic!("a text") };
        assert_eq!((text.frame.grow, text.weight, text.line_height), (1.0, Weight::Semibold, Some(22.0)));
        let Node::TextInput(input) = &row.children[2] else { panic!("an input") };
        assert_eq!(
            (input.keyboard, input.content, input.plain, input.frame.width.as_ref().map(Prop::current)),
            (Keyboard::Email, Some(ContentType::Email), true, Some(120.0))
        );
        assert_eq!(
            row.children[3]
                .frame()
                .map(|frame| [&frame.width, &frame.height].map(|size| size.as_ref().map(Prop::current))),
            Some([Some(40.0), Some(40.0)])
        );
    }

    #[test]
    fn tab_badges_follow_their_signals_and_sharing_and_locale_reach_the_platform() {
        let app = Headless::mount(|| {
            let waiting = signal(2);
            ux! {
                Tabs {
                    Tab {
                        title: "Approvals",
                        icon: icons::CHECK,
                        badge: move || if waiting.get() > 0 { waiting.get().to_string() } else { String::new() },
                        Button { on_click: move || waiting.set(0), "Approve all" }
                        Button { on_click: || share(&format!("My language is {}", locale())), "Share" }
                    }
                    Tab { title: "Me", icon: icons::USER, Icon { path: icons::USER } }
                }
            }
        });
        assert_eq!(app.tab_badges(), ["2", ""]);
        assert!(app.select_tab("Me"));
        assert_eq!(app.icons(), [icons::USER]);
        assert!(app.select_tab("Approvals"));
        app.click("Approve all");
        assert_eq!(app.tab_badges(), ["", ""]);
        app.set_locale("pl-PL");
        app.click("Share");
        assert_eq!(app.shared(), ["My language is pl-PL"]);
    }

    #[component]
    fn Fresh(label: String) -> impl IntoView {
        let options = QueryOptions::new().stale_time(60_000).refetch_every(300_000).retries(2);
        let posts = query_options::<Vec<Post>>("fresh", options, || Request::get("https://api.test/fresh"));
        ux! {
            View {
                match posts.get() {
                    Load::Ready(posts) => { Text { text: format!("{label}: {}", posts.len()) } }
                    Load::Failed(error) => { Text { "{label}: {error}" } }
                    Load::Loading => { Text { "{label}: loading" } }
                }
            }
        }
    }

    #[test]
    fn query_options_control_freshness_refresh_and_retries() {
        let url = "https://api.test/fresh";
        let one = r#"[{"id":1,"title":"One"}]"#;
        let app = Headless::mount(|| {
            ux! {
                Stack {
                    Fresh { label: "A" }
                    Button { on_click: || push("Later", || ux! { Fresh { label: "B" } }), "Open" }
                    Button {
                        on_click: || {
                            let mut posts = query_data::<Vec<Post>>("fresh").unwrap_or_default();
                            posts.push(Post { id: 9, title: "Mine".to_string() });
                            set_query_data("fresh", posts);
                        },
                        "Add locally"
                    }
                }
            }
        });

        // Two failures are retried, with a longer pause each time.
        app.respond(url, Err("offline"));
        assert_eq!((app.texts(), app.pending_requests().len()), (vec!["A: loading".to_string()], 0));
        app.advance(1000);
        app.respond(url, Err("offline"));
        app.advance(1999);
        assert!(app.pending_requests().is_empty());
        app.advance(1);
        app.respond(url, Ok((200, one)));
        assert_eq!(app.texts(), ["A: 1"]);

        // Within the stale time, a new screen uses the cache without fetching.
        app.advance(30_000);
        app.click("Open");
        assert_eq!((app.texts(), app.pending_requests().len()), (vec!["B: 1".to_string()], 0));
        app.back();

        // Cached data can be changed directly, for optimistic updates.
        app.click("Add locally");
        assert_eq!(app.texts(), ["A: 2"]);

        // Changing the data made it fresh again; a minute later it is stale,
        // and opening a screen refreshes it in the background.
        app.advance(60_000);
        app.click("Open");
        assert_eq!((app.texts(), app.pending_requests().len()), (vec!["B: 2".to_string()], 1));
        app.respond(url, Ok((200, one)));
        assert_eq!(app.texts(), ["B: 1"]);
        app.back();

        // The interval refreshes while the query is on screen.
        app.advance(300_000);
        assert!(!app.pending_requests().is_empty());
    }

    #[test]
    fn storage_keeps_values_and_tabs_list_their_titles() {
        let app = Headless::mount(|| {
            ux! {
                Tabs {
                    Tab {
                        title: "Home",
                        icon: icons::HOME,
                        Button { on_click: || storage::set("seen", "yes"), "Mark" }
                    }
                    Tab {
                        title: "More",
                        icon: icons::MORE,
                        Button { on_click: || open_url("https://example.test"), "Site" }
                    }
                }
            }
        });
        assert_eq!(app.tabs(), ["Home", "More"]);
        app.click("Mark");
        assert!(app.select_tab("More") && !app.select_tab("Less"));
        app.click("Site");
        assert_eq!(app.stored("seen").as_deref(), Some("yes"));
        assert_eq!(app.opened_urls(), ["https://example.test"]);
    }

    #[component]
    fn Adaptive() -> impl IntoView {
        // Above the choice of a layout, so both layouts share it.
        let page = signal(0_usize);
        ux! {
            if wide() {
                Row {
                    View {
                        Text { "Sidebar" }
                        Button { on_click: move || page.set(1), "Second" }
                    }
                    match page.get() {
                        0 => { Text { "First page" } }
                        _ => { Text { "Second page" } }
                    }
                }
            } else {
                Tabs {
                    selected: page,
                    Tab { title: "First", Stack { title: "First", Text { "First page" } } }
                    Tab { title: "Second", Stack { title: "Second", Text { "Second page" } } }
                }
            }
        }
    }

    #[test]
    fn a_wide_window_gets_another_layout_with_the_same_state() {
        let app = Headless::mount(Adaptive);
        assert_eq!(app.tabs(), ["First", "Second"]);

        app.resize(1280, 800);
        assert!(app.tabs().is_empty());
        assert_eq!(app.texts(), ["Sidebar", "First page"]);
        app.click("Second");
        assert_eq!(app.texts(), ["Sidebar", "Second page"]);

        // Another wide size replaces nothing.
        let swaps = app.region_swaps();
        app.resize(1600, 900);
        assert_eq!(app.region_swaps(), swaps);

        app.resize(390, 844);
        assert_eq!(app.tabs(), ["First", "Second"]);
        app.resize(1280, 800);
        assert_eq!(app.texts(), ["Sidebar", "Second page"]);
    }

    #[test]
    fn a_phone_held_sideways_is_not_wide() {
        let app = Headless::mount(|| {
            ux! { Text { text: move || format!("{} {}", window_size().width, if wide() { "wide" } else { "narrow" }) } }
        });
        assert_eq!(app.texts(), ["390 narrow"]);
        app.resize(932, 430);
        assert_eq!(app.texts(), ["932 narrow"]);
        app.resize(768, 1024);
        assert_eq!(app.texts(), ["768 wide"]);
    }

    #[derive(Route, Debug, Clone, PartialEq)]
    enum Page {
        #[route("/")]
        Home,
        #[route("/orders")]
        Orders,
        #[route("/orders/{id}")]
        Order { id: u32 },
        #[route("/orders/new")]
        NewOrder,
        #[route("/search/{text}?page={page}&exact={exact}")]
        Search { text: String, page: Option<u32>, exact: bool },
    }

    #[test]
    fn an_address_and_its_route_are_two_forms_of_the_same_thing() {
        let search = Page::Search { text: "zażółć / 50%".into(), page: Some(2), exact: true };
        for page in [Page::Home, Page::Orders, Page::Order { id: 7 }, Page::NewOrder, search] {
            assert_eq!(Page::from_address(&page.address()), Some(page));
        }
        assert_eq!(Page::Order { id: 7 }.address(), "/orders/7");
        assert_eq!(Page::from_address("/orders/"), Some(Page::Orders));
        assert_eq!(
            Page::from_address("/search/a%20b?exact=false#top"),
            Some(Page::Search { text: "a b".into(), page: None, exact: false })
        );
        // Not a number, a missing value, an unknown address.
        assert_eq!(Page::from_address("/orders/seven"), None);
        assert_eq!(Page::from_address("/search/a"), None);
        assert_eq!(Page::from_address("/nowhere"), None);
    }

    /// Two layouts that share the page and its addresses.
    #[component]
    fn Shop() -> impl IntoView {
        let page = signal(0_usize);
        routes(
            move || if page.get() == 0 { Page::Home } else { Page::Orders },
            move |target| match target {
                Page::Home => page.set(0),
                Page::Orders => page.set(1),
                Page::Order { id } => {
                    page.set(1);
                    push("Order", move || ux! { Text { "Order {id}" } });
                }
                Page::NewOrder => sheet(|| ux! { Text { "New order" } }),
                Page::Search { .. } => {}
            },
        );
        ux! {
            if wide() {
                Row {
                    Button { on_click: || go(Page::Orders), "Orders" }
                    match page.get() {
                        0 => { Stack { title: "Home", Text { "Home, wide" } } }
                        _ => { Stack { title: "Orders", Text { "Orders, wide" } } }
                    }
                }
            } else {
                Tabs {
                    selected: page,
                    Tab { title: "Home", Stack { title: "Home", Text { "Home" } } }
                    Tab { title: "Orders", Stack { title: "Orders", Text { "Orders" } } }
                }
            }
        }
    }

    #[test]
    fn a_link_opens_its_screen_and_going_back_restores_the_address() {
        let app = Headless::mount(Shop);
        assert_eq!(app.address(), "/");
        assert!(app.open_link("https://example.com/orders/7"));
        assert_eq!((app.address().as_str(), app.texts()), ("/orders/7", vec!["Order 7".to_string()]));
        app.back();
        assert_eq!(app.address(), "/orders");

        assert!(app.open_link("shop://orders/8"));
        assert_eq!(app.address(), "/orders/8");
        assert!(!app.open_link("shop://nowhere"));
        // With one slash, or three: a scheme has no host.
        assert!(app.open_link("com.example.shop:/orders/9?from=mail"));
        assert_eq!(app.texts(), ["Order 9"]);
        assert!(app.open_link("com.example.shop:///orders/8"));
        assert_eq!(app.address(), "/orders/8");
    }

    #[test]
    fn going_to_a_route_that_nothing_opens_says_why() {
        #[derive(Route)]
        enum Other {
            #[route("/elsewhere")]
            Elsewhere,
        }
        let app = Headless::mount(|| ux! { Button { on_click: || go(Page::Orders), "Orders" } });
        app.click("Orders");
        assert_eq!(app.errors(), ["Nothing can open `/orders`: call `routes(…)` in the root component."]);
        assert!(!app.open_link("shop://orders"));
        assert_eq!(app.errors().len(), 1);
        drop(app);

        let app = Headless::mount(Shop);
        go(Page::Orders);
        assert!(app.errors().is_empty());
        go(Other::Elsewhere);
        assert!(app.errors()[0].starts_with("The app has no route for `/elsewhere`"));
    }

    #[test]
    fn going_to_the_address_under_the_open_screens_closes_them() {
        let app = Headless::mount(Shop);
        app.open_link("/orders/7");
        app.open_link("/orders/8");
        assert_eq!(app.pushed_titles().len(), 2);
        go(Page::Orders);
        assert!(app.pushed_titles().is_empty());
        assert_eq!(app.address(), "/orders");
    }

    /// Shows how many calls of a database have been answered. Each of these events starts one: a change
    /// of the app or its window, and coming back to this screen.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    #[component]
    fn Counts(count: Signal<usize>) -> impl IntoView {
        let load = move || {
            spawn(async move {
                let rows = Database::run("a.db", vec![Sql::new("SELECT 1")]).or(|| Err("no database".into())).await;
                count.update(|count| *count += rows.map_or(0, |rows| rows.len()));
            });
        };
        effect(move || {
            let _ = (app_state(), window_size(), text_scale());
            load();
        });
        on_return(load);
        ux! { Text { "{count}" } }
    }

    #[test]
    #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
    fn a_database_answers_after_everything_that_happens_to_an_app() {
        let count = signal(0);
        let mut app = Headless::mount(move || ux! { Counts { count } });
        app.use_database();
        let answers = |app: &Headless| {
            let now = count.get_untracked();
            count.set(0);
            app.activate();
            now
        };
        assert_eq!(answers(&app), 1);
        app.set_active(false);
        assert_eq!(answers(&app), 1, "set_active");
        app.set_state(AppState::Active);
        assert_eq!(answers(&app), 1, "set_state");
        app.resize(800, 600);
        assert_eq!(answers(&app), 1, "resize");
        app.set_text_scale(1.5);
        assert_eq!(answers(&app), 1, "set_text_scale");
        app.set_text_scale(1.0);
        answers(&app);

        push("More", || ux! { Text { "More" } });
        app.back();
        assert_eq!(answers(&app), 1, "back");
        sheet(|| ux! { Text { "Sheet" } });
        app.swipe_away_sheet();
        assert_eq!(answers(&app), 1, "swipe_away_sheet");

        spawn(async move {
            let rows = Database::run("a.db", vec![Sql::new("SELECT 1")]).or(|| Err("no database".into())).await;
            count.set(rows.map_or(0, |rows| rows.len()));
        });
        app.advance(0);
        assert_eq!(answers(&app), 1, "advance");
        app.reload(move || ux! { Counts { count } });
        assert_eq!(answers(&app), 1, "reload");
    }

    #[test]
    fn a_sheet_can_have_an_address_and_a_link_closes_it() {
        let app = Headless::mount(Shop);
        go(Page::NewOrder);
        assert_eq!((app.sheets(), app.address().as_str()), (1, "/orders/new"));
        app.open_link("/orders");
        assert_eq!((app.sheets(), app.address().as_str()), (0, "/orders"));
    }

    #[test]
    fn moving_through_the_history_closes_and_opens_screens() {
        let app = Headless::mount(Shop);
        go(Page::Orders);
        let list = crate::router::place();
        go(Page::Order { id: 7 });
        let order = crate::router::place();
        go(Page::Home);

        // The order is still open under the other tab.
        crate::router::travel(&order);
        assert_eq!(crate::router::place(), order);
        crate::router::travel(&list);
        assert_eq!((app.address().as_str(), app.pushed_titles().len()), ("/orders", 0));
        // Forward: the screen is gone, so its address opens it again.
        crate::router::travel(&order);
        assert_eq!((app.address().as_str(), app.pushed_titles().len()), ("/orders/7", 1));
    }

    #[test]
    fn a_property_named_like_its_value_is_written_once() {
        #[component]
        fn Sum(left: i32, right: i32) -> impl IntoView {
            let text = (left + right).to_string();
            ux! { Text { text } }
        }
        let (left, right) = (3, 4);
        let app = Headless::mount(move || ux! { View { Sum { left, right } Sum { right, left: 1 } } });
        assert_eq!(app.texts(), ["7", "5"]);
    }

    #[test]
    fn a_button_can_go_to_an_address() {
        let app = Headless::mount(Shop);
        app.resize(1280, 800);
        app.click("Orders");
        assert_eq!((app.address().as_str(), app.texts()), ("/orders", vec!["Orders, wide".to_string()]));
    }

    #[test]
    fn the_title_of_the_window_goes_back_to_whoever_is_still_there() {
        #[component]
        fn Settings() -> impl IntoView {
            window_title("Settings");
            ""
        }
        let is_open = crate::global_signal(false);
        let app = Headless::mount(move || {
            window_title("Letter");
            ux! { View { if is_open.get() { Settings {} } } }
        });
        assert_eq!(app.window_title().as_deref(), Some("Letter"));
        is_open.set(true);
        assert_eq!(app.window_title().as_deref(), Some("Settings"));
        is_open.set(false);
        assert_eq!(app.window_title().as_deref(), Some("Letter"));
    }

    #[native_module(ios, android)]
    trait Printer {
        fn print(text: String, copies: u32) -> Result<u32, String>;
        fn paper_changes() -> Events<bool>;
        fn beep();
    }

    // The compiler refuses it in an app for Linux or Windows, which has no such module.
    #[cfg(not(any(uxide_gtk, uxide_windows)))]
    #[test]
    fn a_native_module_answers_fails_or_is_replaced_by_the_fallback() {
        let app = Headless::mount(|| {
            let status = signal("idle".to_string());
            ux! {
                View {
                    Text { "{status}" }
                    Button {
                        on_click: move || {
                            Printer::print("Hi", 2).or(|| Err("no printer here".into())).then(move |pages| {
                                status.set(match pages {
                                    Ok(pages) => format!("{pages} pages"),
                                    Err(error) => error,
                                });
                            })
                        },
                        "Print"
                    }
                    Button { on_click: || Printer::beep().run(), "Beep" }
                    Button {
                        on_click: move || Printer::beep().otherwise(move || status.set("silent".into())).run(),
                        "Quiet beep"
                    }
                }
            }
        });
        app.click("Print");
        assert_eq!(app.native_calls(), [r#"Printer.print({"text":"Hi","copies":2})"#]);
        assert!(app.reply_native("Printer.print", 3));
        assert_eq!(app.texts(), ["3 pages"]);
        app.click("Print");
        app.fail_native("Printer.print", "out of paper");
        assert_eq!(app.texts(), ["out of paper"]);

        app.remove_module("Printer");
        app.click("Print");
        assert_eq!(app.texts(), ["no printer here"]);
        app.click("Quiet beep");
        assert_eq!(app.texts(), ["silent"]);
        assert!(app.errors().is_empty());
        // Without a fallback the message says what is missing.
        app.click("Beep");
        assert!(app.errors()[0].contains("`Printer` is not available here"));
    }

    #[test]
    fn events_arrive_until_the_screen_that_listens_is_gone() {
        #[component]
        fn Paper() -> impl IntoView {
            let paper = signal(true);
            Printer::paper_changes().or_nothing().each(move |has| paper.set(has));
            ux! { Text { text: move || if paper.get() { "paper" } else { "empty" }.to_string() } }
        }
        let app = Headless::mount(|| {
            ux! { Stack { title: "Home", Button { on_click: || push("Paper", Paper), "Open" } } }
        });
        app.click("Open");
        app.reply_native("Printer.paperChanges", false);
        assert_eq!(app.texts(), ["empty"]);
        app.reply_native("Printer.paperChanges", true);
        assert_eq!(app.texts(), ["paper"]);
        app.back();
        assert!(!app.reply_native("Printer.paperChanges", false));
    }

    #[test]
    fn events_stop_with_the_branch_that_listens() {
        #[component]
        fn Paper() -> impl IntoView {
            Printer::paper_changes().or_nothing().each(|_| {});
            ux! { Text { "listening" } }
        }
        let show = crate::global_signal(true);
        let app = Headless::mount(move || ux! { View { if show.get() { Paper {} } } });
        assert!(app.reply_native("Printer.paperChanges", true));
        show.set(false);
        assert!(!app.reply_native("Printer.paperChanges", true));
    }

    #[test]
    fn a_picked_photo_is_shown_and_sent_with_a_form() {
        let path = std::env::temp_dir().join(format!("uxide test {}.jpg", std::process::id()));
        std::fs::write(&path, b"the photo").expect("the temporary folder can be written");
        let app = Headless::mount(|| {
            let photo = signal(None::<PickedFile>);
            ux! {
                View {
                    Button { on_click: move || pick_photo(move |file| photo.set(Some(file))), "Choose" }
                    if let Some(file) = photo.get() {
                        Image { source: file.url.clone(), alt: "Your photo" }
                        Button {
                            on_click: move || {
                                let form = FormData::new().text("title", "Lunch").file("photo", file.clone());
                                Request::post("https://example.com/photos").send_form(form, |_| {});
                            },
                            "Send"
                        }
                    }
                }
            }
        });
        app.click("Choose");
        // The user changed their mind.
        app.reply_native("Files.pickPhoto", None::<i32>);
        assert!(app.images().is_empty());

        app.click("Choose");
        let url = format!("file://{}", path.display()).replace(' ', "%20");
        let answer = uxv::json!({ "url": url, "name": "a \"b\".jpg", "mime": "image/jpeg", "size": 9 });
        app.reply_native("Files.pickPhoto", answer);
        assert_eq!(app.images(), [url]);
        app.click("Send");
        let request = app.sent_requests().remove(0);
        let body = String::from_utf8(request.body.expect("a form has a body")).expect("this one is text");
        assert!(body.contains("name=\"title\"\r\n\r\nLunch\r\n"), "{body}");
        assert!(body.contains("filename=\"a %22b%22.jpg\"\r\nContent-Type: image/jpeg\r\n\r\nthe photo\r\n"), "{body}");
        let boundary = body.lines().next().unwrap_or_default().to_string();
        assert!(body.ends_with(&format!("{boundary}--\r\n")));
        assert!(request.headers.iter().any(|(_, value)| value.ends_with(&boundary[2..])));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_effect_can_follow_whether_the_app_is_in_front() {
        let app =
            Headless::mount(|| ux! { Text { text: move || if app_active() { "here" } else { "away" }.to_string() } });
        app.set_active(false);
        assert_eq!(app.texts(), ["away"]);
        app.set_active(true);
        assert_eq!(app.texts(), ["here"]);
    }

    #[test]
    fn changing_a_signal_while_it_is_read_says_what_is_wrong_and_where() {
        let count = signal(1);
        let said = |run: &dyn Fn()| {
            let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_err();
            panic.downcast::<&str>().unwrap().to_string()
        };
        assert!(said(&|| count.with(|_| count.set(2))).starts_with("a signal was changed inside of `with`"));
        assert!(said(&|| count.update(|n| *n += count.get())).starts_with("a signal was read inside of `update`"));
        count.set(3);
        assert_eq!(count.get(), 3, "it works again after that");

        let on_another = |run: fn(Signal<i32>)| {
            let panic = std::thread::spawn(move || {
                let _own = signal(7);
                run(count)
            });
            let panic = panic.join().unwrap_err();
            panic.downcast::<&str>().unwrap().starts_with("a signal was used on another thread")
        };
        assert!(on_another(|count| count.set(4)) && on_another(|count| assert_eq!(count.get(), 3)));
        assert_eq!(count.get(), 3);
    }

    #[test]
    fn a_constant_can_be_shown_in_a_text() {
        const MOST: u32 = 5;
        static UNIT: &str = "kg";
        let count = signal(2);
        let app = Headless::mount(move || {
            ux! { View { Text { "{count} of {MOST} {UNIT}" } } }
        });
        count.set(3);
        assert_eq!(app.texts(), ["3 of 5 kg"]);
    }

    #[test]
    fn conditions_texts_and_cases_can_be_written_the_short_way() {
        let app = Headless::mount(|| {
            let on = signal(true);
            let number = signal(1);
            ux! {
                View {
                    if on { Text { "on" } }
                    Text { text: move || if on.get() { "yes" } else { "no" } }
                    match number.get() {
                        1 => Text { "one" },
                        2 => "two",
                        _ => {}
                    }
                    Button {
                        on_click: move || {
                            on.set(false);
                            number.set(2)
                        },
                        "Change"
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["on", "yes", "one"]);
        app.click("Change");
        assert_eq!(app.texts(), ["no", "two"]);
    }

    #[test]
    fn the_inspector_knows_the_signals_of_components_by_name() {
        struct Opaque;
        #[component]
        fn Counter() -> impl IntoView {
            let count = signal(0);
            let (name, secret) = (signal("Ada".to_string()), signal(Opaque));
            let double = memo(move || count.get() * 2);
            ux! {
                View {
                    Text { "{count} {name} {double}" }
                    Button { on_click: move || count.set(5), "Five" }
                    Button { on_click: open_inspector, "Inspect" }
                    if secret.is_alive() { Text { "alive" } }
                }
            }
        }
        let app = Headless::mount(Counter);
        app.click("Five");
        let signals = crate::inspect::signals();
        let find = |name: &str| signals.iter().find(|info| info.name == name).expect("the signal has a name");
        assert_eq!((find("count").value.as_str(), find("count").changes), ("5", 1));
        assert_eq!((find("double").value.as_str(), find("name").value.as_str()), ("10", "\"Ada\""));
        assert_eq!((find("count").component.as_str(), find("count").readers), ("Counter", 2));
        assert!(find("secret").value.contains("Opaque"));
        app.click("Inspect");
        assert!(app.texts().contains(&"count = 5".to_string()));
    }

    #[test]
    fn a_keyed_loop_keeps_the_rows_whose_items_did_not_change() {
        #[component]
        fn Entry(name: String, built: Signal<Vec<String>>) -> impl IntoView {
            built.update(|built| built.push(name.clone()));
            let taps = signal(0);
            let label = format!("tap {name}");
            ux! {
                View {
                    Button { on_click: move || taps.update(|taps| *taps += 1), text: label.clone() }
                    Text { "{name} {taps}" }
                }
            }
        }
        let items = crate::global_signal(vec![(1, "Ada"), (2, "Bob"), (3, "Cy")]);
        let built = crate::global_signal(Vec::new());
        let app = Headless::mount(move || {
            ux! { View { for (id, name) in items.get() { key: id, Entry { name, built } } } }
        });
        app.click("tap Bob");
        assert_eq!(app.texts(), ["Ada 0", "Bob 1", "Cy 0"]);

        // Moved, removed and added; Bob keeps his state.
        items.set(vec![(4, "Di"), (3, "Cy"), (2, "Bob")]);
        assert_eq!(app.texts(), ["Di 0", "Cy 0", "Bob 1"]);
        assert_eq!(built.get(), ["Ada", "Bob", "Cy", "Di"]);

        // Another item under the same key is built again, and equal keys work.
        items.set(vec![(2, "Rob"), (2, "Bob"), (3, "Cy")]);
        assert_eq!(app.texts(), ["Rob 0", "Bob 0", "Cy 0"]);
    }

    #[test]
    fn a_loop_goes_on_following_a_signal_that_its_new_row_has_changed() {
        #[component]
        fn Entry(name: String, names: Signal<Vec<String>>) -> impl IntoView {
            // Changes what the loop has just read, while the loop still runs.
            effect(move || names.update(|_| {}));
            ux! { Text { "{name}" } }
        }
        let names = crate::global_signal(vec!["Ada".to_string()]);
        let app = Headless::mount(move || {
            ux! { View { for name in names.get() { Entry { name, names } } } }
        });
        names.update(|names| names.push("Bob".to_string()));
        assert_eq!(app.texts(), ["Ada", "Bob"]);
        crate::batch(|| names.update(|names| names.push("Cy".to_string())));
        assert_eq!(app.texts(), ["Ada", "Bob", "Cy"]);
    }

    #[test]
    fn a_row_that_edits_its_item_stays_when_the_loop_is_over_the_ids() {
        type People = Signal<Vec<(u32, String)>>;
        #[component]
        fn Entry(id: u32, people: People, built: Signal<u32>) -> impl IntoView {
            built.update(|built| *built += 1);
            let own = people.with_untracked(|people| people.iter().find(|(own, _)| *own == id).cloned());
            let name = signal(own.map(|(_, name)| name).unwrap_or_default());
            effect(move || {
                let name = name.get();
                people
                    .update(|people| people.iter_mut().filter(|own| own.0 == id).for_each(|own| own.1 = name.clone()));
            });
            ux! { TextInput { value: name, placeholder: format!("Name {id}") } }
        }
        let people = crate::global_signal(vec![(1, "Ada".to_string()), (2, "Bob".to_string())]);
        let built = crate::global_signal(0);
        let app = Headless::mount(move || {
            ux! {
                View {
                    for id in people.with(|people| people.iter().map(|person| person.0).collect::<Vec<_>>()) {
                        key: id,
                        Entry { id, people, built }
                    }
                }
            }
        });
        app.type_text("Name 1", "Adam");
        app.type_text("Name 2", "Rob");
        assert_eq!(
            people.with(|people| people.iter().map(|person| person.1.clone()).collect::<Vec<_>>()),
            ["Adam", "Rob"]
        );
        assert_eq!(built.get(), 2, "no letter has built a row again");
    }

    #[test]
    fn layers_and_motion_are_written_like_other_properties() {
        let app = Headless::mount(|| {
            let open = signal(false);
            ux! {
                Layers {
                    Image { source: "map", height: 200 }
                    View {
                        align: Align::End,
                        justify: Justify::End,
                        opacity: move || if open.get() { 1.0 } else { 0.5 },
                        offset_y: move || if open.get() { 0 } else { 40 },
                        animate: 200,
                        appear: Appear::Rise,
                        Button { on_click: move || open.set(true), "Open" }
                        if open { Text { "opened" } }
                    }
                }
            }
        });
        app.click("Open");
        assert_eq!(app.texts(), ["opened"]);
        assert_eq!(app.images(), ["map"]);
    }

    #[test]
    fn nodes_from_an_expression_in_a_branch_are_children_of_the_container() {
        let boxes = || (1..=3).map(|n| ux! { View { Text { "Box {n}" } } }.into_view()).collect::<Vec<Node>>();
        let node = Node::switch(|| 1, move |_| vec![boxes().into_view()]);
        let Node::Dynamic(dynamic) = node else { panic!("a switch is dynamic") };
        let (nodes, _scope) = dynamic.render().expect("the first run shows something");
        assert_eq!(nodes.iter().map(Node::name).collect::<Vec<_>>(), ["View", "View", "View"]);
    }

    #[test]
    fn the_more_exact_padding_wins_in_any_order() {
        let row = Row::new().padding_bottom(96).padding_x(24).padding(16).padding_end(4);
        assert_eq!(row.padding.edges(), crate::view::Edges { top: 16.0, bottom: 96.0, start: 24.0, end: 4.0 });
    }

    #[test]
    fn labels_name_elements_for_screen_readers_and_tests() {
        let app = Headless::mount(|| {
            let (amount, all, gone) = (signal(String::new()), signal(true), signal(false));
            ux! {
                View {
                    Row { on_click: move || gone.set(true), label: "Delete the entry", Icon { path: icons::TRASH } }
                    TextInput { value: amount, label: "Amount" }
                    View { on_click: move || all.set(false), selected: move || all.get(), Text { "All" } }
                    if gone { Text { "gone {amount}" } }
                }
            }
        });
        assert_eq!(app.labels(), ["Delete the entry", "Amount"]);
        assert!(app.type_text("Amount", "5") && app.tap("Delete the entry"));
        assert_eq!(app.texts(), ["All", "gone 5"]);
        assert_eq!(app.is_selected("All"), Some(true));
        app.tap("All");
        assert_eq!(app.is_selected("All"), Some(false));
    }

    #[test]
    fn a_dialog_has_buttons_of_its_own() {
        let app = Headless::mount(|| {
            let deleted = signal(false);
            let ask = move || {
                Dialog::new("Delete?").action("Delete").cancel("Keep").destructive().ask(move || deleted.set(true));
            };
            ux! { View { Button { on_click: ask, "Ask" } if deleted { Text { "deleted" } } } }
        });
        app.click("Ask");
        assert_eq!(app.dialog_buttons(), ["Keep", "Delete"]);
        app.answer_dialog(true);
        assert_eq!(app.texts(), ["deleted"]);
    }

    #[test]
    fn pop_to_root_closes_every_screen_of_the_stack() {
        #[component]
        fn Deep(level: i32) -> impl IntoView {
            ux! {
                View {
                    Text { "level {level}" }
                    Button { on_click: move || push("", move || ux! { Deep { level: level + 1 } }), "Deeper" }
                    Button { on_click: pop_to_root, "Top" }
                }
            }
        }
        let app = Headless::mount(|| ux! { Stack { Deep { level: 0 } } });
        app.click("Deeper");
        app.click("Deeper");
        assert_eq!(app.texts(), ["level 2"]);
        app.click("Top");
        assert_eq!(app.texts(), ["level 0"]);
    }

    #[test]
    fn closing_an_app_runs_its_cleanup_before_the_next_one_starts() {
        #[component]
        fn Player() -> impl IntoView {
            crate::on_cleanup(|| storage::set("stopped", "yes"));
            ux! { Text { "Playing" } }
        }
        let first = Headless::mount(Player);
        drop(first);
        let second = Headless::mount(Player);
        assert_eq!(second.stored("stopped"), None);
        // Still open when the third one replaces it.
        let _third = Headless::mount(Player);
        drop(second);
    }

    #[test]
    fn a_native_element_gets_data_that_follows_its_signals() {
        let app = Headless::mount(|| {
            let points = signal(vec![1, 2]);
            ux! {
                View {
                    { crate::Native::new("Chart").data_with(move || points.get()) }
                    Button { on_click: move || points.update(|points| points.push(3)), "Add" }
                }
            }
        });
        assert_eq!(app.native_data("Chart"), Some(uxv::json!([1, 2])));
        app.click("Add");
        assert_eq!(app.native_data("Chart"), Some(uxv::json!([1, 2, 3])));
    }

    #[test]
    fn a_canvas_draws_again_when_a_signal_changes_and_follows_a_finger() {
        let app = Headless::mount(|| {
            let points = signal(vec![10.0, 30.0]);
            let place = signal(None);
            ux! {
                View {
                    Canvas {
                        height: 100,
                        label: "Chart",
                        shapes: move |size: Size| {
                            let line = points.get().into_iter().enumerate().map(|(x, y)| (x as f64, size.height - y));
                            vec![Shape::line(line, 2, Color::Accent), Shape::text("0", size.width, 100)]
                        },
                        on_hold: move |at: Option<Point>| place.set(at.map(|at| at.x)),
                    }
                    Text { text: move || format!("{:?}", place.get()) }
                    Button { on_click: move || points.update(|points| points.push(50.0)), "Add" }
                }
            }
        });
        let drawn = |points: &[(f64, f64)]| {
            vec![Shape::line(points.iter().copied(), 2, Color::Accent), Shape::text("0", 390, 100)]
        };
        assert_eq!(app.shapes("Chart"), drawn(&[(0.0, 90.0), (1.0, 70.0)]));
        app.click("Add");
        assert_eq!(app.shapes("Chart"), drawn(&[(0.0, 90.0), (1.0, 70.0), (2.0, 50.0)]));
        assert!(app.hold("Chart", Some((12.0, 5.0))));
        assert_eq!(app.texts(), ["Some(12.0)"]);
        app.hold("Chart", None);
        assert_eq!(app.texts(), ["None"]);
    }

    #[test]
    fn a_bar_gets_round_corners_that_fit_into_it() {
        let bar = Shape::bar(0, 0, 10, 40).corner_radius(100);
        let crate::canvas::Mark::Outline { segments, .. } = &bar.mark else { panic!("a bar is an outline") };
        assert_eq!(segments[0], crate::Segment::MoveTo(5.0, 0.0));
        assert_eq!(segments.len(), 10);
        // Again on a round one changes nothing.
        assert_eq!(bar.clone().corner_radius(3), bar);
    }

    #[test]
    fn a_lost_socket_connects_again_and_says_hello_again() {
        let url = "wss://example.com/chat";
        let app = Headless::mount(|| {
            crate::http::set_base_url("https://example.com/");
            let shown = signal(true);
            let last = signal(0);
            ux! {
                View {
                    if shown {
                        {
                            let chat = crate::socket("/chat", move |number: i32| last.set(number));
                            effect(move || {
                                if chat.is_open() {
                                    chat.send(&"hello");
                                }
                            });
                            ux! { Text { "{last}" } }
                        }
                    }
                    Button { on_click: move || shown.set(false), "Leave" }
                }
            }
        });
        assert!(app.socket_sent(url).is_empty(), "nothing is sent before the server answers");
        assert!(app.socket_open(url));
        app.socket_receive(url, "7");
        assert_eq!(app.texts(), ["7"]);
        // Lost twice in a row: a second, then two.
        for wait in [1_000, 2_000] {
            assert!(app.socket_lose(url));
            app.advance(wait - 1);
            assert!(!app.socket_lose(url), "it still waits");
            app.advance(1);
        }
        app.socket_open(url);
        assert_eq!(app.socket_sent(url), ["\"hello\"", "\"hello\""]);
        // Coming back to the app does not wait.
        app.socket_lose(url);
        app.set_active(false);
        app.set_active(true);
        assert!(app.socket_open(url));
        app.click("Leave");
        assert!(!app.socket_receive(url, "8"), "it closes with its screen");
        app.advance(60_000);
        assert!(!app.socket_open(url));
        assert!(app.errors().is_empty());
        crate::http::set_base_url("");
    }

    #[test]
    fn a_download_reports_its_progress_and_ends_as_a_file() {
        let url = "https://example.com/film";
        let app = Headless::mount(move || {
            let state = signal(String::new());
            let start = move || {
                Request::get(url).download(
                    "a/film.mp4",
                    move |progress| state.set(format!("{:?}", progress.fraction())),
                    move |file| {
                        state.set(file.map_or_else(|error| error, |file| format!("{} {}", file.name, file.size)))
                    },
                );
            };
            ux! { View { Text { "{state}" } Button { on_click: start, "Load" } } }
        });
        app.click("Load");
        app.progress(url, 25, Some(100));
        assert_eq!(app.texts(), ["Some(0.25)"]);
        app.progress(url, 30, None);
        assert_eq!(app.texts(), ["None"]);
        assert!(app.respond(url, Ok((200, "12345"))));
        assert_eq!(app.texts(), ["a-film.mp4 5"]);
        assert!(!app.respond(url, Ok((200, ""))), "it is over");
        app.click("Load");
        app.respond(url, Ok((404, "")));
        assert_eq!(app.texts(), ["The server answered 404"]);
    }

    #[test]
    fn a_list_is_pulled_and_its_rows_are_swiped_away() {
        let app = Headless::mount(|| {
            let names = signal(vec!["Ada", "Grace", "Edsger"]);
            let loading = signal(false);
            let menu = signal(String::new());
            ux! {
                View {
                    Row {
                        on_click: move || menu.set("tap".into()),
                        on_long_press: move || menu.set("menu".into()),
                        Text { "Hold me" }
                    }
                    View { on_drag: move |drag: Drag| menu.set(format!("{} {}", drag.x, drag.done)), Text { "Card" } }
                    Text { "{menu}" }
                    List {
                        count: move || names.with(Vec::len),
                        row: move |index| ux! {
                            Text {
                                text: move || {
                                    names.with(|names| names.get(index.get()).copied().unwrap_or_default().to_string())
                                },
                            }
                        },
                        on_swipe: ("Delete", move |index| {
                            names.update(|names| {
                                names.remove(index);
                            })
                        }),
                        on_refresh: move || loading.set(true),
                        refreshing: move || loading.get(),
                    }
                    Button { on_click: move || loading.set(false), "Loaded" }
                }
            }
        });
        assert!(app.long_press("Hold me"));
        assert_eq!(app.texts()[2], "menu");
        assert!(app.drag("Card", 40.0, 0.0));
        assert_eq!(app.texts()[2], "40 true");
        assert!(app.swipe_row(1));
        assert_eq!(app.texts()[3..], ["Ada", "Edsger"]);
        assert!(app.pull_to_refresh());
        app.advance(5_000);
        assert!(app.is_refreshing(), "it lasts as long as the app says");
        app.click("Loaded");
        assert!(!app.is_refreshing());
    }

    #[test]
    fn an_effect_hears_of_a_change_that_the_system_made_while_it_ran() {
        let (index, items) = (signal(0), signal(vec!["a", "b"]));
        let shown = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = shown.clone();
        effect(move || {
            let text = items.with(|items| items[index.get()]);
            log.borrow_mut().push(text);
            // A table asks for its rows as soon as one of them has another height.
            if index.get_untracked() == 0 {
                crate::reactive::from_outside(|| index.set(1));
            }
        });
        assert_eq!(*shown.borrow(), ["a", "b"]);
        // It still hears of what comes later.
        items.set(vec!["c", "d"]);
        assert_eq!(*shown.borrow(), ["a", "b", "d"]);
    }

    #[test]
    fn a_second_tap_does_nothing_while_the_first_one_still_waits() {
        let app = Headless::mount(|| {
            let (made, held) = (signal(0), signal(0));
            ux! {
                View {
                    Button {
                        on_click: async move || {
                            sleep(500).await;
                            made.update(|made| *made += 1);
                        },
                        "Create"
                    }
                    // Whoever wants every tap starts a task for each.
                    Button {
                        on_click: move || {
                            spawn(async move {
                                sleep(500).await;
                                held.update(|held| *held += 1);
                            })
                        },
                        "Like"
                    }
                    Text { "{made} made, {held} liked" }
                }
            }
        });
        for name in ["Create", "Create", "Like", "Like"] {
            app.click(name);
        }
        app.advance(500);
        assert_eq!(app.texts(), ["1 made, 2 liked"]);
        app.click("Create");
        app.advance(500);
        assert_eq!(app.texts(), ["2 made, 2 liked"]);
    }

    /// Stands for a type of a library that has to be dropped in its runtime.
    struct Client(Rc<Cell<Option<bool>>>);

    impl Drop for Client {
        fn drop(&mut self) {
            self.0.set(Some(INSIDE.get()));
        }
    }

    thread_local! {
        static INSIDE: Cell<bool> = const { Cell::new(false) };
    }

    struct Marks;

    impl crate::Runtime for Marks {
        fn enter(&self, run: &mut dyn FnMut()) {
            let before = INSIDE.replace(true);
            run();
            INSIDE.set(before);
        }
    }

    #[test]
    fn what_a_screen_and_a_task_held_is_dropped_inside_the_runtime() {
        crate::set_runtime(Marks);
        let [by_screen, by_task, by_end] = [(); 3].map(|()| Rc::new(Cell::new(None)));
        let (screen, task, end) = (Rc::clone(&by_screen), Rc::clone(&by_task), Rc::clone(&by_end));
        let app = Headless::mount(move || {
            let shown = signal(true);
            let end = Client(end.clone());
            // No screen owns it, so it is still there at the end of the test.
            after(0, move || {
                spawn(async move {
                    sleep(1_000_000).await;
                    drop(end);
                })
            });
            let (screen, task) = (screen.clone(), task.clone());
            ux! {
                View {
                    Button { on_click: move || shown.set(false), "Close" }
                    if shown.get() {
                        {
                            let task = Client(task.clone());
                            spawn(async move {
                                sleep(1_000_000).await;
                                drop(task);
                            });
                            let kept = stored(Rc::new(Client(screen.clone())));
                            ux! { Text { text: move || if kept.get().0.get().is_none() { "open" } else { "" } } }
                        }
                    }
                }
            }
        });
        app.advance(1);
        assert_eq!((by_screen.get(), by_task.get()), (None, None));
        app.click("Close");
        assert_eq!((by_screen.get(), by_task.get(), by_end.get()), (Some(true), Some(true), None));
        drop(app);
        assert_eq!(by_end.get(), Some(true));
    }

    #[test]
    fn an_async_handler_waits_for_answers_of_the_user_and_the_server() {
        let app = Headless::mount(|| {
            let log = signal(Vec::<String>::new());
            let address = "https://example.com/todo".to_string();
            ux! {
                View {
                    // Captures a `String`, and can run more than once.
                    Button {
                        on_click: async move || {
                            if !Dialog::new("Delete?").action("Delete").await {
                                return log.update(|log| log.push("kept".into()));
                            }
                            let answer = Request::delete(&address).await;
                            log.update(|log| {
                                log.push(answer.map_or_else(|error| error, |answer| answer.status.to_string()))
                            });
                            sleep(500).await;
                            log.update(|log| log.push("rested".into()));
                        },
                        "Delete"
                    }
                    Text { text: move || log.with(|log| log.join(", ")) }
                }
            }
        });
        app.click("Delete");
        app.answer_dialog(false);
        assert_eq!(app.texts(), ["kept"]);
        app.click("Delete");
        app.answer_dialog(true);
        app.respond("https://example.com/todo", Ok((204, "")));
        assert_eq!(app.texts(), ["kept, 204"]);
        app.advance(499);
        assert_eq!(app.texts(), ["kept, 204"]);
        app.advance(1);
        assert_eq!(app.texts(), ["kept, 204, rested"]);
    }

    #[test]
    fn async_code_of_a_screen_stops_with_the_screen() {
        let ticks = Rc::new(Cell::new(0));
        let counted = ticks.clone();
        let app = Headless::mount(move || {
            let shown = signal(true);
            let counted = counted.clone();
            ux! {
                View {
                    if shown { Ticking { counted: counted.clone() } }
                    Button { on_click: move || shown.set(false), "Hide" }
                }
            }
        });
        app.advance(2_500);
        assert_eq!(ticks.get(), 2);
        app.click("Hide");
        app.advance(5_000);
        assert_eq!(ticks.get(), 2);
    }

    #[component]
    fn Ticking(counted: Rc<Cell<u32>>) -> impl IntoView {
        spawn(async move {
            loop {
                sleep(1_000).await;
                counted.set(counted.get() + 1);
            }
        });
        ux! { Text { "on" } }
    }

    #[test]
    fn a_panic_in_async_code_shows_its_message_and_ends_only_that_code() {
        let app = Headless::mount(|| {
            let clicks = signal(0);
            ux! {
                View {
                    Button {
                        on_click: async move || {
                            sleep(10).await;
                            panic!("no such thing")
                        },
                        "Fail"
                    }
                    Button {
                        on_click: async move || {
                            sleep(10).await;
                            clicks.update(|clicks| *clicks += 1)
                        },
                        "Work"
                    }
                    Text { "{clicks}" }
                }
            }
        });
        app.click("Fail");
        app.click("Work");
        app.advance(10);
        assert_eq!(app.texts(), ["1"]);
        assert!(app.errors()[0].contains("no such thing"));
    }

    #[test]
    fn code_woken_by_another_thread_goes_on_with_the_next_event() {
        let (send, receive) = std::sync::mpsc::channel::<std::task::Waker>();
        let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let app = {
            let ready = ready.clone();
            Headless::mount(move || {
                let state = signal("waiting");
                let (send, ready) = (send.clone(), ready.clone());
                spawn(async move {
                    std::future::poll_fn(|polling| {
                        if ready.load(std::sync::atomic::Ordering::SeqCst) {
                            return std::task::Poll::Ready(());
                        }
                        let _ = send.send(polling.waker().clone());
                        std::task::Poll::Pending
                    })
                    .await;
                    state.set("done");
                });
                ux! { Text { "{state}" } }
            })
        };
        let other = std::thread::spawn(move || {
            ready.store(true, std::sync::atomic::Ordering::SeqCst);
            receive.recv().unwrap().wake();
        });
        other.join().unwrap();
        assert_eq!(app.texts(), ["waiting"]);
        app.advance(0);
        assert_eq!(app.texts(), ["done"]);
    }

    #[test]
    fn async_code_runs_inside_the_runtime_of_the_app() {
        thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
        struct Own;
        impl crate::Runtime for Own {
            fn enter(&self, run: &mut dyn FnMut()) {
                INSIDE.set(true);
                run();
                INSIDE.set(false);
            }
        }
        crate::set_runtime(Own);
        let app = Headless::mount(|| {
            let seen = signal(Vec::new());
            spawn(async move {
                seen.update(|seen| seen.push(INSIDE.get()));
                sleep(5).await;
                seen.update(|seen| seen.push(INSIDE.get()));
            });
            ux! { Text { text: move || format!("{:?}", seen.get()) } }
        });
        app.advance(5);
        assert_eq!(app.texts(), ["[true, true]"]);
        assert!(!INSIDE.get());
    }

    #[test]
    fn work_from_other_threads_reaches_the_main_thread_in_order() {
        let app = Headless::mount(|| {
            let log = signal(String::new());
            let ui = main_thread();
            std::thread::spawn(move || {
                for letter in ["a", "b", "c"] {
                    ui.run(move || log.update(|log| log.push_str(letter)));
                }
            })
            .join()
            .unwrap();
            ux! { Text { "{log}" } }
        });
        app.advance(0);
        assert_eq!(app.texts(), ["abc"]);
    }

    #[test]
    fn a_cover_has_a_stack_and_keys_of_its_own_over_an_open_sheet() {
        let (locked, keys) = (signal(false), signal(0));
        let app = Headless::mount(move || {
            cover(locked, move || {
                on_key(move |_| keys.update(|keys| *keys += 1));
                ux! { Stack { title: "Locked", Button { on_click: || push("Forgot", || "Ask Ada"), "Forgot" } } }
            });
            ux! { Button { on_click: || sheet(|| ux! { Stack { title: "Sheet", Text { "In the sheet" } } }), "Open" } }
        });
        app.click("Open");
        locked.set(true);
        app.press_key("1");
        assert_eq!(keys.get(), 1);
        app.click("Forgot");
        assert_eq!(app.texts(), ["Ask Ada"]);
        locked.set(false);
        assert_eq!(app.texts(), ["In the sheet"]);
    }

    #[test]
    fn a_second_app_on_the_same_thread_gets_frames_too() {
        for _ in 0..2 {
            let frames = signal(0);
            let app = Headless::mount(move || {
                on_frame(move |_| frames.update(|frames| *frames += 1));
                ""
            });
            app.advance(160);
            assert_eq!(frames.get(), 10);
        }
    }

    #[test]
    fn frames_come_as_long_as_the_branch_that_wants_them_is_there() {
        let (moving, frames) = (signal(true), signal(0));
        let app = Headless::mount(move || {
            ux! {
                View {
                    if moving.get() {
                        {
                            on_frame(move |_| frames.update(|frames| *frames += 1));
                            "moving"
                        }
                    }
                }
            }
        });
        app.advance(160);
        assert_eq!(frames.get(), 10);
        // In the background nobody sees them.
        app.set_active(false);
        app.advance(160);
        let paused = frames.get();
        assert!(paused <= 11);
        app.set_active(true);
        app.advance(32);
        assert!(frames.get() > paused);
        moving.set(false);
        let last = frames.get();
        app.advance(160);
        assert_eq!(frames.get(), last);
    }

    #[test]
    fn changes_in_one_frame_update_a_text_once() {
        let updates = Rc::new(Cell::new(0));
        let seen = updates.clone();
        let app = Headless::mount(move || {
            let (a, b) = (signal(0), signal(0));
            on_frame(move |_| {
                a.update(|a| *a += 1);
                b.update(|b| *b += 1);
            });
            effect(move || {
                let _both = (a.get(), b.get());
                seen.set(seen.get() + 1);
            });
            "still"
        });
        app.advance(16);
        assert_eq!(updates.get(), 2);
    }

    #[test]
    fn an_async_query_that_fails_to_end_reports_it() {
        let app = Headless::mount(|| {
            let total = query_async(
                || "total".into(),
                QueryOptions::new(),
                async || -> Result<u32, String> {
                    sleep(5).await;
                    panic!("lost")
                },
            );
            ux! { Text { text: move || format!("{:?}", total.get()) } }
        });
        app.advance(10);
        assert!(app.texts()[0].contains("without a result"), "{:?}", app.texts());
    }

    #[test]
    fn a_picture_follows_a_signal() {
        let app = Headless::mount(|| {
            let number = signal(1);
            ux! {
                View {
                    Image {
                        source: move || format!("https://example.com/{}.jpg", number.get()),
                        placeholder: Color::Surface,
                    }
                    Button { on_click: move || number.set(2), "Next" }
                }
            }
        });
        assert_eq!(app.images(), ["https://example.com/1.jpg"]);
        app.click("Next");
        assert_eq!(app.images(), ["https://example.com/2.jpg"]);
    }

    #[test]
    fn fields_say_when_they_get_and_lose_the_focus() {
        let app = Headless::mount(|| {
            let (name, code) = (signal(String::new()), signal(String::new()));
            let log = signal(Vec::<&str>::new());
            let first = focus_handle();
            ux! {
                View {
                    TextInput {
                        value: name,
                        placeholder: "Name",
                        focus: first,
                        on_focus: move || log.update(|log| log.push("in")),
                        on_blur: move || log.update(|log| log.push("out")),
                    }
                    TextInput { value: code, placeholder: "Code" }
                    Text {
                        text: move || format!("{} {} {}", log.get().join(","), first.is_focused(), keyboard_visible()),
                    }
                    Button { on_click: move || first.take(), "Edit" }
                    Button { on_click: hide_keyboard, "Close" }
                }
            }
        });
        assert_eq!(app.focused(), None);
        app.click("Edit");
        assert_eq!((app.focused().as_deref(), app.texts()[0].as_str()), (Some("Name"), "in true true"));
        app.type_text("Code", "7");
        assert_eq!((app.focused().as_deref(), app.texts()[0].as_str()), (Some("Code"), "in,out false true"));
        app.click("Close");
        assert_eq!((app.focused(), app.texts()[0].as_str()), (None, "in,out false false"));
    }

    #[test]
    fn a_color_keeps_what_it_is_when_it_becomes_see_through() {
        const TINT: Color = Color::Accent.alpha(0.2);
        assert_eq!(TINT.parts(), (Color::Accent, 0.2));
        for color in [Color::Text, Color::Separator, Color::Success, Color::Custom("brand"), Color::hex(0x102030)] {
            assert_eq!(color.alpha(0.4).parts(), (color, 0.4));
            assert_eq!((color.alpha(1.0), color.alpha(0.0)), (color, Color::Clear));
        }
        assert_eq!(Color::rgba(1, 2, 3, 0.4).alpha(0.5).parts(), (Color::Rgb(1, 2, 3), 0.2));
        let theme = Theme::new().custom_alpha("scrim", 0, 0.4, 0, 0.6);
        assert_eq!(theme.alphas_of(Color::Custom("scrim")), (0.4, 0.6));
        assert_eq!(theme.color(Color::Custom("scrim"), 0, 0).alphas_of(Color::Custom("scrim")), (1.0, 1.0));
    }

    #[test]
    fn a_header_follows_signals_and_its_buttons_go_with_their_component() {
        let app = Headless::mount(|| {
            let (unread, editing, log) = (signal(2), signal(true), signal(Vec::<&str>::new()));
            #[component]
            fn Save(log: Signal<Vec<&'static str>>) -> impl IntoView {
                header_action(None, "Save", move || log.update(|log| log.push("saved")));
                ux! { Text { "Changed" } }
            }
            ux! {
                Tabs {
                    Tab {
                        title: "Chats",
                        Stack {
                            title: move || format!("Chats ({})", unread.get()),
                            action: (icons::PLUS, "New chat", move || unread.update(|unread| *unread += 1)),
                            if editing { Save { log: log } }
                            Button { on_click: move || editing.set(false), "Stop" }
                            Button {
                                on_click: || {
                                    sheet(|| {
                                        set_title(|| "Not here".into());
                                        ux! { Text { "Sheet" } }
                                    })
                                },
                                "Sheet"
                            }
                            Text { text: move || log.get().join(",") }
                        }
                    }
                }
            }
        });
        assert_eq!(app.title().as_deref(), Some("Chats (2)"));
        app.click("New chat");
        assert_eq!(app.title().as_deref(), Some("Chats (3)"));
        assert!(app.click("Save"));
        assert_eq!(app.texts(), ["Changed", "saved"]);
        app.click("Stop");
        assert_eq!(app.header_actions(), ["New chat"]);
        assert!(!app.click("Save"));
        app.click("Sheet");
        assert_eq!(app.title(), None);
        dismiss();
        assert_eq!(app.title().as_deref(), Some("Chats (3)"));
    }

    #[test]
    fn a_stack_in_a_sheet_has_screens_of_its_own() {
        let app = Headless::mount(|| {
            let edit = || ux! { Stack { title: "Edit", Button { on_click: || push("Color", || "Red"), "Color" } } };
            ux! {
                Stack {
                    title: "Notes",
                    Button { on_click: move || sheet(edit), "Edit" }
                    Button { on_click: || push("Note", || "Milk"), "Open" }
                }
            }
        });
        app.click("Edit");
        assert_eq!(app.title().as_deref(), Some("Edit"));
        app.click("Color");
        assert_eq!((app.title().as_deref(), app.texts()), (Some("Color"), vec!["Red".to_string()]));
        assert!(app.back());
        assert_eq!(app.title().as_deref(), Some("Edit"));
        dismiss();
        assert_eq!(app.title().as_deref(), Some("Notes"));
        app.click("Open");
        assert_eq!((app.title().as_deref(), app.texts()), (Some("Note"), vec!["Milk".to_string()]));
    }

    #[test]
    fn a_button_in_the_title_bar_can_be_first_and_red() {
        #[component]
        fn Note() -> impl IntoView {
            header_action(None, "Save", || {});
            header_action(icons::TRASH, "Delete", pop).leading().destructive();
            "Milk"
        }
        let app = Headless::mount(|| {
            ux! { Stack { title: "Notes", Button { on_click: || push("Note", || ux! { Note {} }), "Open" } } }
        });
        app.click("Open");
        assert_eq!(app.header_actions(), ["Save", "Delete"]);
        assert!(app.click("Delete"));
        assert_eq!(app.title().as_deref(), Some("Notes"));
    }

    #[test]
    fn a_size_can_follow_a_signal() {
        let _app = Headless::mount(|| "");
        let points = signal(80);
        let node = ux! { View { width: points, height: move || points.get() / 2, max_width: 300 } }.into_view();
        let frame = node.frame().unwrap();
        let now = || [&frame.width, &frame.height, &frame.max_width].map(|size| size.as_ref().map(Prop::current));
        assert_eq!(now(), [Some(80.0), Some(40.0), Some(300.0)]);
        points.set(200);
        assert_eq!(now(), [Some(200.0), Some(100.0), Some(300.0)]);
    }

    #[test]
    fn a_list_in_columns_speaks_of_single_items() {
        let signals = std::rc::Rc::new(std::cell::Cell::new(None));
        let kept = signals.clone();
        let app = Headless::mount(move || {
            let (count, columns, picked) = (signal(5_usize), signal(2_usize), signal(None));
            kept.set(Some((count, columns, picked)));
            ux! {
                List {
                    columns: columns,
                    gap: 12,
                    count: count,
                    on_select: move |index| picked.set(Some(index)),
                    row: |index: Signal<usize>| ux! { Text { "Photo {index}" } },
                }
            }
        });
        let (count, columns, picked) = signals.get().unwrap();
        let photos = |count: usize| (0..count).map(|index| format!("Photo {index}")).collect::<Vec<_>>();
        assert_eq!(app.texts(), photos(5));
        assert!(app.click("Photo 3"));
        assert_eq!(picked.get(), Some(3));
        columns.set(3);
        assert_eq!(app.texts(), photos(5));
        count.set(2);
        assert_eq!(app.texts(), photos(2));
    }

    #[test]
    fn a_click_presses_whatever_has_the_text() {
        let app = Headless::mount(|| {
            let pressed = signal(String::new());
            ux! {
                View {
                    View {
                        on_click: move || pressed.set("card".into()),
                        Text { "Milk" }
                        Button { disabled: true, "Buy" }
                    }
                    List {
                        count: 2,
                        on_select: move |row| pressed.set(format!("row {row}")),
                        row: |row: Signal<usize>| ux! { Text { "Row {row}" } },
                    }
                    Text { "{pressed}" }
                }
            }
        });
        assert!(app.click("Milk"));
        assert!(app.texts().contains(&"card".to_string()));
        assert!(app.click("Row 1"));
        assert!(app.texts().contains(&"row 1".to_string()));
        assert!(!app.click("Buy") && !app.click("Bread"));
    }

    #[test]
    fn every_test_has_folders_of_its_own_that_go_away_with_it() {
        let app = Headless::mount(|| "");
        let (data, cache) = (data_dir().unwrap(), cache_dir().unwrap());
        assert!(data.is_dir() && cache.is_dir() && data != cache);
        std::fs::write(data.join("a.txt"), "a").unwrap();
        assert_eq!(data_dir().as_ref(), Some(&data));
        let other = Headless::mount(|| "");
        assert_ne!(data_dir().as_ref(), Some(&data));
        drop((app, other));
        assert!(!data.exists());
    }

    #[test]
    #[cfg(not(any(uxide_gtk, uxide_windows)))]
    fn a_folder_on_another_thread_of_a_test_says_what_to_do() {
        let _app = Headless::mount(|| "");
        let panic = std::thread::spawn(data_dir).join().unwrap_err();
        assert!(panic.downcast_ref::<String>().unwrap().contains("hand the path over"));
    }

    #[test]
    fn a_property_takes_a_value_a_closure_in_a_variable_or_a_signal() {
        #[component]
        fn Tag(text: Prop<String>) -> impl IntoView {
            ux! { Text { text: text } }
        }
        let app = Headless::mount(|| {
            let (name, open, many) = (signal("a".to_string()), signal(false), signal(2usize));
            let shout = move || name.get().to_uppercase();
            let closed = move || !open.get();
            ux! {
                View {
                    background: Color::Surface,
                    opacity: 1,
                    Text { text: shout, color: Color::Accent }
                    Text { text: name }
                    Text { text: format!("{}!", 1) }
                    Tag { text: name }
                    Tag { text: "tag" }
                    Button { disabled: closed, on_click: move || name.set("c".into()), "Change" }
                    Button {
                        on_click: move || {
                            open.set(true);
                            many.set(1)
                        },
                        "Open"
                    }
                    List { count: many, row: |_| ux! { Text { "row" } } }
                    List { count: 1, row: |_| ux! { Text { "one" } } }
                }
            }
        });
        assert_eq!(app.is_disabled("Change"), Some(true));
        app.click("Open");
        app.click("Change");
        assert_eq!(app.texts(), ["C", "c", "1!", "c", "tag", "row", "one"]);
    }

    /// An app with two tabs, for the tests below.
    #[component]
    fn TwoTabs() -> impl IntoView {
        let (signed_in, tab) = (signal(true), signal(0_usize));
        ux! {
            if signed_in {
                Tabs {
                    selected: tab,
                    Tab {
                        title: "One",
                        icon: icons::HOME,
                        Stack {
                            title: "One",
                            Button { on_click: || push("Details", || ux! { Text { "Details of one" } }), "Open" }
                            Button { on_click: move || after(10, move || tab.set(1)), "Other tab, later" }
                            Button { on_click: move || after(20, move || tab.set(0)), "This tab, later" }
                            Button { on_click: move || after(30, move || signed_in.set(false)), "Sign out, later" }
                        }
                    }
                    Tab { title: "Two", icon: icons::USER, Stack { title: "Two", Text { "Content of two" } } }
                }
            } else {
                Text { "Signed out" }
            }
        }
    }

    #[test]
    fn only_the_selected_tab_is_visible() {
        let app = Headless::mount(TwoTabs);
        assert!(app.texts().is_empty());
        assert_eq!((app.tabs(), app.title()), (vec!["One".to_string(), "Two".to_string()], Some("One".to_string())));
    }

    #[test]
    fn a_pushed_screen_stays_in_its_tab_and_goes_away_with_its_stack() {
        let app = Headless::mount(TwoTabs);
        for later in ["Other tab, later", "This tab, later", "Sign out, later", "Open"] {
            assert!(app.click(later));
        }
        assert_eq!(app.texts(), ["Details of one"]);
        app.advance(10);
        assert_eq!((app.texts(), app.pushed_titles().len()), (vec!["Content of two".to_string()], 0));
        app.advance(10);
        assert_eq!(app.pushed_titles(), ["Details"]);
        app.advance(10);
        assert_eq!(app.texts(), ["Signed out"]);
    }

    #[test]
    fn a_sheet_can_be_closed_below_another_one_and_tells_who_closed_it() {
        let log = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = log.clone();
        let sheets = Rc::new(Cell::new(None));
        let given = sheets.clone();
        let app = Headless::mount(move || {
            let open = move || {
                let (first, second) = (seen.clone(), seen.clone());
                let call = Sheet::open(|| ux! { Text { "Call" } });
                call.on_dismiss(move |by| first.borrow_mut().push(("call", by))).modal(true);
                let settings = Sheet::open(|| ux! { Text { "Settings" } });
                settings.on_dismiss(move |by| second.borrow_mut().push(("settings", by)));
                given.set(Some((call, settings)));
            };
            ux! { Button { on_click: open, "Open" } }
        });
        app.click("Open");
        let (call, settings) = sheets.get().unwrap();
        call.dismiss();
        call.dismiss();
        assert_eq!((app.texts(), app.sheets()), (vec!["Settings".to_string()], 1));
        assert!(!call.is_open() && settings.is_open());
        assert!(app.swipe_away_sheet());
        assert_eq!(*log.borrow(), [("call", Dismissed::ByApp), ("settings", Dismissed::ByUser)]);

        app.click("Open");
        dismiss();
        assert!(!app.swipe_away_sheet(), "only the app closes a modal sheet");
        assert_eq!(app.texts(), ["Call"]);
    }

    #[test]
    fn a_cover_hides_everything_and_leaves_it_as_it_was() {
        let app = Headless::mount(|| {
            let (locked, name) = (signal(true), signal(String::new()));
            cover(locked, move || {
                ux! {
                    View {
                        Text { "Locked" }
                        Button { on_click: move || locked.set(false), "Unlock" }
                        Button { on_click: || sheet(|| ux! { Text { "Ask for help" } }), "Help" }
                    }
                }
            });
            after(100, move || locked.set(true));
            after(100, || sheet(|| ux! { Text { "A call" } }));
            ux! {
                Stack {
                    title: "Notes",
                    Button {
                        on_click: move || push("Note", move || ux! { TextInput { value: name, placeholder: "Text" } }),
                        "New"
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["Locked"]);
        app.click("Unlock");
        app.click("New");
        app.type_text("Text", "Buy bread");
        app.advance(100);
        assert_eq!((app.texts(), app.sheets()), (vec!["Locked".to_string()], 1));
        app.click("Help");
        assert_eq!(app.texts(), ["Ask for help"]);
        assert!(app.swipe_away_sheet());
        app.click("Unlock");
        assert_eq!(app.texts(), ["A call"]);
        app.swipe_away_sheet();
        assert_eq!(app.pushed_titles(), ["Note"]);
        assert!(app.errors().is_empty());
    }

    #[test]
    fn a_disabled_container_ignores_taps_and_says_so() {
        let taps = Rc::new(Cell::new(0));
        let count = taps.clone();
        let app = Headless::mount(move || {
            let ready = signal(false);
            ux! {
                View {
                    Row {
                        disabled: move || !ready.get(),
                        on_click: move || count.set(count.get() + 1),
                        Icon { path: icons::LOCK }
                        Text { "Save" }
                    }
                    Button { on_click: move || ready.set(true), "Fill in" }
                }
            }
        });
        assert_eq!((app.tap("Save"), app.is_disabled("Save")), (false, Some(true)));
        app.click("Fill in");
        assert_eq!((app.tap("Save"), app.is_disabled("Save"), taps.get()), (true, Some(false), 1));
    }

    #[test]
    fn an_answer_has_its_headers_and_the_clock_can_be_set() {
        let url = "https://example.test/limits";
        let app = Headless::mount(move || {
            let (wait, at) = (signal(String::new()), signal(0.0));
            let ask = move || {
                Request::get(url).send(move |answer| {
                    let answer = answer.unwrap();
                    wait.set(format!("{} {:?}", answer.status, answer.header("retry-after")));
                    at.set(timestamp());
                })
            };
            ux! { View { Button { on_click: ask, "Ask" } Text { text: wait } Text { "{at}" } } }
        });
        app.set_time(1_000_000.0);
        app.click("Ask");
        app.advance(500);
        assert!(app.respond_with(url, Response::new(429).with_header("Retry-After", "120")));
        assert_eq!(app.texts(), ["429 Some(\"120\")", "1000500"]);
    }

    #[test]
    fn a_component_from_another_module_needs_one_import() {
        mod parts {
            use crate as uxide;
            use uxide::prelude::*;

            #[component]
            pub fn Badge(title: String) -> impl IntoView {
                ux! { Text { "{title}" } }
            }
        }
        use parts::Badge;
        let app = Headless::mount(|| ux! { Badge { title: "Hello" } });
        assert_eq!(app.texts(), ["Hello"]);
    }

    #[test]
    fn the_language_is_one_the_app_has() {
        let app = Headless::mount(|| "");
        app.set_locale("pl-PL");
        assert_eq!(language(), "pl");
        crate::set_languages(&["en", "pt-BR", "pl"]);
        assert_eq!(language(), "pl");
        app.set_locale("pt-PT");
        assert_eq!(language(), "pt-BR");
        app.set_locale("ja");
        assert_eq!(language(), "en");
        crate::set_languages(&[]);
    }

    #[test]
    fn several_elements_side_by_side_take_the_place_of_one() {
        #[component]
        fn Labelled(label: String) -> impl IntoView {
            ux! {
                Text { text: label.clone() }
                if !label.is_empty() { Text { "has a label" } }
                "content"
            }
        }
        let app = Headless::mount(|| ux! { Row { Labelled { label: "Name" } Text { "end" } } });
        assert_eq!(app.texts(), ["Name", "has a label", "content", "end"]);
    }

    #[test]
    fn a_control_without_a_name_is_found() {
        let app = Headless::mount(|| {
            #[allow(deprecated)] // This is what the test is about.
            let without = ux! {
                View {
                    View { on_click: || {}, Icon { path: "M1 1" } }
                    Row { on_click: || {}, Image { source: "cat" } }
                    TextInput {}
                }
            };
            ux! {
                View {
                    { without }
                    View { on_click: || {}, label: "Delete", Icon { path: "M2 2" } }
                    View { on_click: || {}, Icon { path: "M3 3", label: "Home" } }
                    Row { on_click: || {}, View { Text { "Open" } } }
                    Row { on_click: || {}, Image { source: "cat", alt: "A cat" } }
                    TextInput { placeholder: "Name" }
                    TextInput { label: "Amount" }
                }
            }
        });
        assert_eq!(app.unnamed_controls(), ["button with Icon M1 1", "button with Image cat", "TextInput"]);
    }

    #[test]
    fn single_sides_win_over_all_sides() {
        let card = crate::View::new().border(1).border_top(3).corner_radius(8).corner_radius_bottom(0);
        let edges = card.border_edges();
        assert_eq!((edges.top, edges.bottom, edges.start, edges.end), (3.0, 1.0, 1.0, 1.0));
        assert_eq!(card.corners(), (8.0, 0.0));
    }

    #[test]
    fn a_layout_can_follow_the_size_of_texts() {
        let app = Headless::mount(|| {
            ux! { View { if crate::text_scale() > 1.5 { Text { "column" } } else { Text { "row" } } } }
        });
        app.set_text_scale(2.0);
        assert_eq!(app.texts(), ["column"]);
        app.set_text_scale(1.0);
    }

    #[test]
    fn a_movement_of_the_app_hears_that_people_want_less_motion() {
        let app = Headless::mount(|| {
            ux! { Text { text: move || if crate::reduced_motion() { "still" } else { "moving" }.to_string() } }
        });
        assert_eq!(app.texts(), ["moving"]);
        app.set_reduced_motion(true);
        assert_eq!(app.texts(), ["still"]);
        // The next test begins as every phone does.
        assert_eq!(Headless::mount(|| crate::reduced_motion().to_string()).texts(), ["false"]);
    }

    #[test]
    fn the_other_half_of_an_app_hears_of_less_motion_and_does_not_send_it_back() {
        use crate::patches::inside::{News, all_news, on_news};
        let _app = Headless::mount(|| "");
        let told = Rc::new(std::cell::RefCell::new(Vec::new()));
        let heard = told.clone();
        on_news(move |news| heard.borrow_mut().push(news));
        News::read(&News::LessMotion(true).write()).unwrap().hear();
        assert!(crate::reduced_motion() && told.borrow().is_empty());
        assert!(all_news().contains(&News::LessMotion(true)));
        crate::set_reduced_motion(false);
        assert_eq!(*told.borrow(), [News::LessMotion(false)]);
        on_news(|_| {});
    }

    #[test]
    fn a_file_is_saved_where_the_user_says() {
        let app = Headless::mount(|| {
            let saved = signal(None);
            let save = move || save_file("a/b.csv", "text/csv", "x,y", move |answer| saved.set(Some(answer)));
            ux! { View { Button { on_click: save, "Save" } Text { text: move || format!("{:?}", saved.get()) } } }
        });
        app.click("Save");
        assert_eq!(app.native_calls(), [r#"Exports.save({"name":"a-b.csv","mime":"text/csv","data":"eCx5"})"#]);
        app.reply_native("Exports.save", true);
        assert_eq!(app.texts(), ["Some(Ok(true))"]);
    }

    #[test]
    fn a_permission_that_was_refused_can_be_allowed_in_the_settings() {
        use crate::{Access, Permission};
        let app = Headless::mount(|| {
            let asked = signal(String::new());
            let ask = move || Permission::Camera.ask(move |granted| asked.set(format!("asked {granted}")));
            ux! {
                View {
                    Button { on_click: ask, "Ask" }
                    Text { text: asked }
                    Text { text: || format!("{:?} {:?}", Permission::Camera.access(), Permission::Location.access()) }
                    if Permission::Camera.access() == Access::Denied {
                        Button { on_click: crate::open_app_settings, "Settings" }
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["", "NotAsked NotAsked"]);
        app.deny(Permission::Camera);
        app.click("Ask");
        assert_eq!(app.texts(), ["asked false", "Denied NotAsked"]);
        app.click("Settings");
        assert_eq!(app.opened_urls(), ["app-settings:"]);
        app.grant(Permission::Camera);
        assert_eq!(app.texts(), ["asked false", "Granted NotAsked"]);
        assert!(app.native_calls().is_empty());
    }

    #[test]
    fn a_native_element_reports_what_it_likes() {
        let app = Headless::mount(|| {
            let last = signal(String::new());
            let pad = Native::new("Pad").on_event(move |(x, name): (f64, String)| last.set(format!("{name} {x}")));
            ux! { View { { pad } Text { text: last } } }
        });
        assert!(app.native_event("Pad", uxv::json!([1.5, "tap"])));
        assert_eq!(app.texts(), ["tap 1.5"]);
        assert!(!app.native_event("Other", 1));
        app.native_event("Pad", "nonsense");
        assert_eq!((app.texts(), app.errors().len()), (vec!["tap 1.5".to_string()], 1));
    }

    #[test]
    fn a_wrong_text_leads_to_its_signal_and_to_what_changed_it() {
        #[component]
        fn Total(sum: Signal<i32>) -> impl IntoView {
            ux! { Text { "Total {sum}" } }
        }
        #[component]
        fn Shop() -> impl IntoView {
            let sum = signal(0);
            ux! {
                View {
                    Total { sum: sum }
                    Button {
                        on_click: async move || {
                            sleep(100).await;
                            sum.set(9);
                        },
                        "Later"
                    }
                    if sum.get() > 1 { Text { "many" } }
                }
            }
        }
        let app = Headless::mount(Shop);
        let find = |text: &str| {
            let all = crate::inspect::elements();
            all.iter().find(|info| info.text.as_deref() == Some(text)).cloned().expect("there is such an element")
        };
        let total = find("Total 0");
        assert_eq!(
            (total.name, total.component, total.signals.as_slice()),
            ("Text", Some("Total"), &["sum".to_string()][..])
        );
        assert!(total.place.contains("lib.rs:"));
        let view = crate::inspect::elements().into_iter().find(|info| Some(info.id) == total.parent).unwrap();
        assert_eq!((view.name, view.component), ("View", Some("Shop")));

        // The handler is to blame, also after it has waited.
        app.click("Later");
        app.advance(100);
        let change = crate::inspect::changes().pop().unwrap();
        assert_eq!(change.signal, "sum");
        assert!(change.cause.unwrap().starts_with("on_click, "));
        assert!(change.elements.iter().any(|element| element.starts_with("Text, ")));
        // What came with the change is a part of the tree.
        assert_eq!(find("many").parent, Some(view.id));
    }

    #[test]
    fn a_file_on_a_server_turns_things_off_and_asks_for_an_update() {
        let app = Headless::mount(|| {
            crate::load_flags("https://example.com/app.json");
            ux! {
                View {
                    if crate::flag("shop", true) { Text { "Shop" } }
                    Text { text: || crate::flag_value("size", 10).to_string() }
                    if crate::update_required() { Button { on_click: crate::open_store, "Update" } }
                }
            }
        });
        assert_eq!(app.texts(), ["Shop", "10"]);
        // Nonsense changes nothing.
        app.respond("https://example.com/app.json", Ok((200, "<html>")));
        assert_eq!(app.texts(), ["Shop", "10"]);
        // Coming back soon does not ask again, later does.
        app.set_active(false);
        app.set_active(true);
        assert!(app.pending_requests().is_empty());
        app.set_active(false);
        app.advance(11 * 60 * 1000);
        app.set_active(true);
        let file =
            r#"{ "flags": { "shop": false, "size": 20 }, "minimum_build": 9, "store": { "headless": "https://x.y" } }"#;
        app.respond("https://example.com/app.json", Ok((200, file)));
        assert_eq!(app.texts(), ["20"]);
        app.click("Update");
        assert_eq!(app.opened_urls(), ["https://x.y"]);
        assert!(app.stored("uxide.flags").is_some());
    }

    #[test]
    fn the_next_start_hears_of_a_panic() {
        let mount = |seen: Signal<Option<crate::CrashReport>>| {
            Headless::mount(move || {
                crate::on_crash_report(move |report| seen.set(Some(report)));
                ux! { Button { on_click: || panic!("no such order"), "Break" } }
            })
        };
        let first = mount(signal(None));
        first.click("Break");
        assert_eq!(first.errors().len(), 1);
        let written = std::fs::read_to_string(crate::data_dir().unwrap().join("uxide-crash.json")).unwrap();

        let _app = Headless::mount(|| "");
        std::fs::write(crate::data_dir().unwrap().join("uxide-crash.json"), written).unwrap();
        let seen = signal(None);
        crate::on_crash_report(move |report| seen.set(Some(report)));
        let report: crate::CrashReport = seen.get().expect("there was a panic");
        assert!(report.message.contains("no such order") && report.message.contains("lib.rs"));
        assert!(!report.ended, "the app went on");
        assert_eq!((report.platform.as_str(), report.build), ("headless", 1));
        // It is told once.
        crate::on_crash_report(|_| panic!("again"));
    }

    #[test]
    fn two_fingers_pinch_a_container_unless_it_is_disabled() {
        let (zoom, disabled) = (signal(1.0), signal(false));
        let app = Headless::mount(move || {
            ux! {
                View {
                    on_pinch: move |pinch: Pinch| {
                        if pinch.done {
                            zoom.set(pinch.scale)
                        }
                    },
                    disabled: move || disabled.get(),
                    Text { "Photo" }
                }
            }
        });
        assert!(app.pinch("Photo", 2.5));
        assert_eq!(zoom.get(), 2.5);
        disabled.set(true);
        app.pinch("Photo", 1.0);
        assert_eq!(zoom.get(), 2.5);
        assert!(!app.pinch("Elsewhere", 2.0));
    }

    #[test]
    fn a_row_of_a_list_goes_to_another_place() {
        let songs = signal(vec!["One", "Two", "Three"]);
        let app = Headless::mount(move || {
            ux! {
                List {
                    count: move || songs.with(Vec::len),
                    row: move |index| ux! {
                        Text { text: move || songs.with(|songs| songs.get(index.get()).copied().unwrap_or_default()) }
                    },
                    on_move: move |from, to| {
                        songs.update(|songs| {
                            let song = songs.remove(from);
                            songs.insert(to, song);
                        })
                    },
                }
            }
        });
        assert!(app.move_row(0, 2));
        assert_eq!(app.texts(), ["Two", "Three", "One"]);
        assert!(!app.move_row(0, 3), "there is no fourth place");
    }

    #[test]
    fn a_request_takes_any_method_and_body() {
        let app = Headless::mount(|| {
            let send = || Request::new("PATCH", "/order").body("text/xml", "<order/>").send(|_| {});
            ux! { Button { on_click: send, "Send" } }
        });
        app.click("Send");
        let request = &app.sent_requests()[0];
        assert_eq!((request.method.as_str(), request.body.as_deref()), ("PATCH", Some(b"<order/>".as_slice())));
        assert!(request.headers.contains(&("Content-Type".into(), "text/xml".into())));
    }

    #[test]
    fn a_screen_hears_when_it_is_on_top_again() {
        thread_local! {
            static HEARD: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        fn hear(name: &'static str) {
            on_return(move || HEARD.with_borrow_mut(|heard| heard.push(name)));
        }
        fn third() -> impl IntoView {
            hear("third");
            ux! {
                View {
                    Button { on_click: pop, "Close third" }
                    Button { on_click: pop_to_root, "Close all" }
                    Button {
                        on_click: || {
                            pop();
                            push("Fourth", || ux! { Button { on_click: pop, "Close fourth" } })
                        },
                        "Swap"
                    }
                }
            }
        }
        fn second() -> impl IntoView {
            hear("second");
            ux! {
                View {
                    Button { on_click: || push("Third", third), "Open third" }
                    Button { on_click: || sheet(|| "Sheet"), "Open sheet" }
                }
            }
        }
        let app = Headless::mount(|| {
            hear("first");
            ux! { Stack { title: "First", Button { on_click: || push("Second", second), "Open second" } } }
        });
        let heard = || HEARD.take().join(" ");
        app.click("Open second");
        assert_eq!(heard(), "", "appearing is not coming back");
        app.click("Open sheet");
        app.swipe_away_sheet();
        assert_eq!(heard(), "second");
        app.click("Open third");
        app.click("Close third");
        assert_eq!(heard(), "second");
        app.click("Open third");
        app.click("Swap");
        assert_eq!(heard(), "", "another screen is on top");
        app.click("Close fourth");
        assert_eq!(heard(), "second");
        app.click("Open third");
        app.click("Close all");
        assert_eq!(heard(), "first", "only the one that is seen");
    }

    #[test]
    fn the_rows_around_a_moved_one_make_room() {
        let order = |from, to| {
            let mut shown = [0; 5];
            (0..5).for_each(|item| shown[crate::view::moved_index(item, from, to)] = item);
            shown
        };
        assert_eq!(order(1, 3), [0, 2, 3, 1, 4]);
        assert_eq!(order(3, 1), [0, 3, 1, 2, 4]);
        assert_eq!(order(2, 2), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn each_mount_has_its_own_state() {
        let (first, second) = (Headless::mount(Counter), Headless::mount(Counter));
        first.click("Add");
        assert_eq!(first.texts()[1], "Count: 1");
        assert_eq!(second.texts()[1], "Count: 0");
    }

    #[test]
    fn a_box_fits_around_a_text_of_a_canvas() {
        let _app = Headless::mount(|| "");
        let label = || Shape::text("4 Aug 2026", 100, 50).font_size(20).font("Barlow Condensed");
        let width = 10.0 * 20.0 * 0.55;
        let expected = |x: f64| crate::Bounds { x, y: 50.0 - 19.0, width, height: 24.0 };
        assert_eq!(label().bounds(), expected(100.0));
        assert_eq!(label().align(Align::Center).bounds(), expected(100.0 - width / 2.0));
        assert_eq!(label().align(Align::End).bounds(), expected(100.0 - width));
        let bar = Shape::bar(10, 20, 30, 40).corner_radius(8).bounds();
        assert_eq!(bar, crate::Bounds { x: 10.0, y: 20.0, width: 30.0, height: 40.0 });
        assert_eq!(Shape::line([(5, 9), (1, 3)], 2, Color::Accent).bounds().height, 6.0);
        let nothing: [(f64, f64); 0] = [];
        assert_eq!(Shape::line(nothing, 2, Color::Accent).bounds(), crate::Bounds::default());
    }

    // Clippy looks at this too: the closures that the macro writes are no mistake of the app.
    #[test]
    fn a_condition_and_a_match_can_be_a_call_of_a_closure() {
        let count = signal(0);
        let last = move || (count.get() > 0).then(|| count.get());
        let label = move || if count.get() > 1 { "many" } else { "few" };
        let app = Headless::mount(move || {
            ux! {
                View {
                    if let Some(last) = last() { Text { "{last}" } }
                    match label() {
                        label => { Text { text: label } }
                    }
                }
            }
        });
        assert_eq!(app.texts(), ["few"]);
        count.set(2);
        assert_eq!(app.texts(), ["2", "many"]);
    }

    #[test]
    fn every_page_with_rust_is_tested_and_a_block_that_does_not_run_says_why() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut folders = vec![root.join("docs/src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|kind| kind != "md") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let page = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                let blocks = || text.lines().map(str::trim_start).filter(|line| line.starts_with("```rust"));
                assert!(
                    blocks().next().is_none() || include_str!("lib.rs").contains(&format!("\"{page}\",")),
                    "add {page} to `pages!` in lib.rs"
                );
                for block in blocks().filter(|line| line.contains("ignore") || line.contains("no_run")) {
                    assert!(block.contains(" ("), "{page}: say why, as in `rust,ignore (needs a server)`: {block}");
                }
            }
        }
    }
}
