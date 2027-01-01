//! Linux backend: creates one GTK 4 widget per element, once.
//!
//! | Element      | GTK                                                              |
//! |--------------|------------------------------------------------------------------|
//! | `View`       | a widget of Uxide that places its children by `layout.rs`        |
//! | `Row`        | the same                                                         |
//! | `Layers`     | the same, with its children on top of each other                 |
//! | `ScrollView` | `gtk::ScrolledWindow` around one                                 |
//! | `Text`       | `gtk::Label`                                                     |
//! | `Button`     | `gtk::Button`                                                    |
//! | `TextInput`  | `gtk::Entry`, or `gtk::TextView` for several lines               |
//! | `Image`      | a widget of Uxide that paints a `gdk::Texture`                   |
//! | `Switch`     | `gtk::Switch`                                                    |
//! | `Spinner`    | `gtk::Spinner`                                                   |
//! | `Icon`       | a widget that draws the path                                     |
//! | `Canvas`     | a widget that draws the shapes                                   |
//! | `List`       | `gtk::ListView`, which reuses its rows                           |
//! | `Tabs`       | `gtk::Stack` with a list at the side, or a row below             |
//! | `Stack`      | `gtk::Stack` with a bar for the title and a way back             |
//!
//! The app is one program with one thread for the interface: the main loop of GLib runs on
//! the main thread, GTK calls the handler of a `Button` there as a Rust closure, and a
//! signal sets the property of a widget with a function call. As on the other platforms, a
//! property that depends on signals gets an effect that sets that one property.
//!
//! This module is compiled only with `--cfg uxide_gtk, uxide_windows`, because a server for Linux has
//! the same target.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};

use crate::language::{self, right_to_left, words};
pub(crate) use crate::library;
use crate::module::{Cancel, NativeCall};
use crate::platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, finish_reload, guard, set_platform,
};
use crate::reactive::{Scope, effect, hot, untrack};
use crate::theme::theme;
use crate::view::Color;
use crate::window::{AppState, set_app_state, set_reduced_motion, set_text_scale, set_window_size};

mod boxes;
mod elements;
pub(crate) mod gstreamer;
mod lists;
pub(crate) mod menus;
mod motion;
pub(crate) mod net;
mod paint;
mod pictures;
mod screens;
pub(crate) mod storage;

pub(crate) use elements::{
    build_button, build_canvas, build_icon, build_image, build_keyed, build_native, build_spinner, build_switch,
    build_text_input,
};
pub(crate) use lists::build_list;
pub(crate) use screens::{build_stack, build_tabs};

// For custom native elements, and for tests.
pub use gtk4;

/// Makes the widget of a custom element on Linux.
pub type NativeView = Rc<dyn Fn() -> gtk4::Widget>;

/// What an element becomes, and the app's root.
pub(crate) type Built = gtk4::Widget;
pub(crate) type BuiltRoot = gtk4::Widget;

thread_local! {
    static WINDOW: RefCell<Option<gtk4::ApplicationWindow>> = const { RefCell::new(None) };
    /// What the app is built into.
    static INSIDE: RefCell<Option<boxes::BoxView>> = const { RefCell::new(None) };
    /// The size of the window at the first start, and the smallest one.
    static SIZES: Cell<((i32, i32), (i32, i32))> = const { Cell::new(((1000, 720), (0, 0))) };
    /// The signals and effects of the app.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
    /// What went wrong before there was a window to say it in.
    static EARLY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Links that arrived before the app was there.
    static LINKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WAITS: RefCell<Option<Waits>> = const { RefCell::new(None) };
    /// Whether the app itself closes the window.
    static CLOSES: Cell<bool> = const { Cell::new(false) };
    static ON_KEY: Cell<Option<OnKey>> = const { Cell::new(None) };
    /// Whether the user has been in the app.
    static HAD_FOCUS: Cell<bool> = const { Cell::new(false) };
    /// What the terminal has said already.
    static SAID: RefCell<HashSet<String>> = RefCell::default();
    /// The widgets of the elements that modules can work with, by their number.
    static ELEMENTS: RefCell<HashMap<u64, glib::WeakRef<gtk4::Widget>>> = RefCell::default();
}

/// The widget of an element, while it is on the screen.
pub(crate) fn widget_of(element: crate::ElementRef) -> Option<gtk4::Widget> {
    ELEMENTS.with_borrow(|all| all.get(&element.id()).and_then(glib::WeakRef::upgrade))
}

// ---------------------------------------------------------------------------
// Start and end
// ---------------------------------------------------------------------------

/// How large the window is at first, and how small people can make it: `[gtk]` in `uxide.toml`.
pub fn set_sizes(width: i32, height: i32, min_width: i32, min_height: i32) {
    SIZES.set(((width.max(min_width), height.max(min_height)), (min_width, min_height)));
}

/// Runs the app until its window is closed. `app_main` is what `#[uxide::main]` makes of the
/// function under it. The program that `uxide build gtk` generates calls it, on the main thread.
pub fn run(app_main: fn()) -> std::process::ExitCode {
    if WINDOW.with_borrow(Option::is_some) {
        // Newer code in the program that runs already, see `load`.
        reload(app_main);
        return std::process::ExitCode::SUCCESS;
    }
    load_fonts();
    set_platform(Rc::new(Gtk));
    crate::tasks::set_call_home(|| {
        glib::idle_add_full(glib::Priority::DEFAULT, || {
            crate::tasks::run_ready();
            glib::ControlFlow::Break
        });
    });
    // Before the application is made, which needs the id that this sets.
    guard(app_main);

    let application = gtk4::Application::builder().flags(gio::ApplicationFlags::HANDLES_OPEN).build();
    let id = crate::app_info().id;
    if gio::Application::id_is_valid(&id) {
        application.set_application_id(Some(&id));
    }
    application.connect_activate(|application| guard(|| open(application)));
    application.connect_open(|application, links, _| {
        LINKS.with_borrow_mut(|all| all.extend(links.iter().map(|link| link.uri().to_string())));
        guard(|| open(application));
    });
    // While GTK and the signals are still there; later they end in any order.
    application.connect_shutdown(|_| {
        guard(|| {
            screens::end();
            drop(APP_SCOPE.take());
            net::end();
        });
        drop((WINDOW.take(), INSIDE.take()));
    });
    // The other arguments belong to the app, not to GTK.
    let mut arguments: Vec<String> = std::env::args().take(1).collect();
    arguments.extend(std::env::args().skip(1).filter(|argument| argument.contains("://")));
    application.run_with_args(&arguments).into()
}

/// Shows newer code in the same window. The framework stays loaded, and carries the state over.
fn reload(app_main: fn()) {
    let Some(inside) = INSIDE.with_borrow(Clone::clone) else { return };
    // Another backend for the router, which notes the open screens then.
    set_platform(Rc::new(Gtk));
    guard(app_main);
    hot::begin();
    screens::close_all();
    drop(APP_SCOPE.take());
    inside.items().iter().for_each(|item| inside.take_away(item));
    show(&inside);
    finish_reload();
}

/// Builds the app that `launch` has got.
fn show(inside: &boxes::BoxView) {
    // On its own, so that there is a window also when this fails.
    guard(|| {
        if let Some(app) = crate::take_launched() {
            let ((), scope) = Scope::run(|| {
                follow_theme();
                screens::show_root(inside, &app());
            });
            APP_SCOPE.set(Some(scope));
        }
    });
}

/// With `uxide run gtk --hot` a file names the library with the newest code of the app.
fn follow_new_code() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(file) = std::env::var_os("UXIDE_HOT") else { return };
    let mut loaded = std::fs::read_to_string(&file).unwrap_or_default();
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let newest = std::fs::read_to_string(&file).unwrap_or_default();
        if !newest.is_empty() && newest != loaded {
            guard(|| load(&newest));
            loaded = newest;
        }
        glib::ControlFlow::Continue
    });
}

/// Older code stays loaded: values that it has created may live on.
fn load(path: &str) {
    let main = library::open(path).and_then(|library| library::find(library, "__uxide_run"));
    let Some(main) = main else {
        return Gtk.show_error("Could not load the new code. Stop `uxide run` and start it again.");
    };
    // SAFETY: `#[uxide::main]` makes a function with this name and type, and the same compiler has
    // built it a moment ago.
    let main = unsafe { std::mem::transmute::<*mut std::ffi::c_void, fn() -> std::process::ExitCode>(main) };
    let _ = main();
}

/// Makes the fonts that ship with the app known, for this program alone.
fn load_fonts() {
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigAppFontAddDir(config: *mut std::ffi::c_void, folder: *const std::ffi::c_char) -> i32;
    }
    let folder = pictures::data().join("fonts");
    let path = std::ffi::CString::new(folder.as_os_str().as_encoded_bytes());
    if let (true, Ok(path)) = (folder.is_dir(), path) {
        // SAFETY: null means the configuration in use, and the path is a valid C string that the
        // function only reads. Nothing else uses fonts yet.
        unsafe { FcConfigAppFontAddDir(std::ptr::null_mut(), path.as_ptr()) };
    }
}

type OnKey = fn(&str, bool, bool, bool, bool) -> bool;

/// Hands keys to the module for them: the name, whether Ctrl, Shift and Alt are held, and whether
/// the cursor is in a field. It returns whether the key was used.
pub(crate) fn on_keys(run: OnKey) {
    ON_KEY.set(Some(run));
}

/// Listens to the keys of the whole window.
fn follow_keys(root: &gtk4::Overlay) {
    let keys = gtk4::EventControllerKey::new();
    // Before the focused widget: a button would keep the return key for itself, and `pressed`
    // knows what belongs to a field.
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    keys.connect_key_pressed(|_, key, _, held| {
        let Some(run) = ON_KEY.get() else { return glib::Propagation::Proceed };
        let name = match key {
            gdk::Key::Return | gdk::Key::KP_Enter => "Enter".to_string(),
            gdk::Key::Escape => "Escape".to_string(),
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => "Tab".to_string(),
            gdk::Key::BackSpace => "Backspace".to_string(),
            gdk::Key::Delete | gdk::Key::KP_Delete => "Delete".to_string(),
            gdk::Key::Up | gdk::Key::KP_Up => "Up".to_string(),
            gdk::Key::Down | gdk::Key::KP_Down => "Down".to_string(),
            gdk::Key::Left | gdk::Key::KP_Left => "Left".to_string(),
            gdk::Key::Right | gdk::Key::KP_Right => "Right".to_string(),
            gdk::Key::Page_Up => "PageUp".to_string(),
            gdk::Key::Page_Down => "PageDown".to_string(),
            key => match key.to_unicode() {
                Some(letter) if !letter.is_control() => letter.to_string(),
                _ => key.name().map(String::from).unwrap_or_default(),
            },
        };
        let is_held = |modifier| held.contains(modifier);
        let focused = window().and_then(|window| gtk4::prelude::GtkWindowExt::focus(&window));
        let in_field = focused.is_some_and(|field| field.is::<gtk4::Text>() || field.is::<gtk4::TextView>());
        let ctrl = is_held(gdk::ModifierType::CONTROL_MASK) || is_held(gdk::ModifierType::SUPER_MASK);
        let (shift, alt) = (is_held(gdk::ModifierType::SHIFT_MASK), is_held(gdk::ModifierType::ALT_MASK));
        if run(&name, ctrl, shift, alt, in_field) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    root.add_controller(keys);
}

/// Opens the window with the app. Somebody who starts the app again gets the same window.
fn open(application: &gtk4::Application) {
    if let Some(window) = WINDOW.with_borrow(Clone::clone) {
        window.present();
        return follow_links();
    }
    let ((width, height), smallest) = SIZES.get();
    let size: (i32, i32, bool) = crate::storage::get_json(WINDOW_KEY).unwrap_or((width, height, false));
    let window = gtk4::ApplicationWindow::builder()
        .application(application)
        .title(crate::app_info().name)
        .default_width(size.0)
        .default_height(size.1)
        .maximized(size.2)
        .build();
    window.connect_close_request(|window| {
        let mut may = CLOSES.get();
        if !may {
            // A mistake in there must not keep the window open for ever.
            may = true;
            guard(|| may = crate::may_close());
        }
        if !may {
            return glib::Propagation::Stop;
        }
        // Of a window that fills the screen this is the size it goes back to.
        let (width, height) = window.default_size();
        guard(|| crate::storage::set_json(WINDOW_KEY, &(width, height, window.is_maximized())));
        glib::Propagation::Proceed
    });
    // Always as large as the inside of the window, whatever is in it.
    let inside = boxes::BoxView::new(boxes::Arrangement::Flow(crate::layout::Flow::column()));
    let root = gtk4::Overlay::builder().child(&inside).build();
    root.set_size_request(smallest.0, smallest.1);
    window.set_child(Some(&root));
    WINDOW.set(Some(window.clone()));
    set_window_size(size.0.into(), size.1.into());
    follow_window(&window, &inside);
    follow_text_size();
    follow_motion();
    if language::is_known() {
        // The app may have other languages than the system.
        gtk4::Widget::set_default_direction(if right_to_left() {
            gtk4::TextDirection::Rtl
        } else {
            gtk4::TextDirection::Ltr
        });
    }
    follow_keys(&root);
    screens::begin(root);
    show(&inside);
    INSIDE.set(Some(inside));
    follow_new_code();
    window.present();
    EARLY.take().iter().for_each(|message| Gtk.show_error(message));
    follow_links();
}

fn follow_links() {
    for link in LINKS.take() {
        let waiting = WAITS.with_borrow(|waiting| {
            waiting.as_ref().filter(|(start, _)| link.starts_with(start.as_str())).map(|(_, run)| run.clone())
        });
        guard(|| match waiting {
            Some(run) => run(link),
            None => {
                crate::router::open_link(&link);
            }
        });
    }
}

/// How a link starts, and who gets it.
type Waits = (String, Rc<dyn Fn(String)>);

/// Links that start like this are not for the screens of the app for now: signing in waits for one.
pub(crate) fn wait_for_link(waits: Option<Waits>) {
    WAITS.set(waits);
}

/// The widgets of all elements that are there, by their number.
pub(crate) fn all_elements() -> Vec<(u64, gtk4::Widget)> {
    ELEMENTS.with_borrow(|all| all.iter().filter_map(|(id, widget)| Some((*id, widget.upgrade()?))).collect())
}

/// Where the size of the window is kept until the next start.
const WINDOW_KEY: &str = "uxide.window";

/// Keeps `window_size()` and `app_state()` up to date.
fn follow_window(window: &gtk4::ApplicationWindow, inside: &boxes::BoxView) {
    let inside = inside.downgrade();
    window.connect_realize(move |window| {
        let Some(surface) = window.surface() else { return };
        let inside = inside.clone();
        surface.connect_layout(move |_, _, _| {
            let inside = inside.clone();
            // GTK gives the widgets their places now, so none may change before it is done.
            soon(move || {
                if let Some(inside) = inside.upgrade().filter(|inside| inside.width() > 0) {
                    set_window_size(inside.width().into(), inside.height().into());
                }
            });
        });
        if let Some(toplevel) = surface.downcast_ref::<gdk::Toplevel>() {
            toplevel.connect_state_notify(|_| soon(look_at_state));
        }
    });
    window.connect_is_active_notify(|_| soon(look_at_state));
}

/// Tells the app when `app_state()` has changed.
fn look_at_state() {
    let state = state();
    // A new window gets the focus only after it is shown. That is no way out of the app.
    if state == AppState::Active {
        HAD_FOCUS.set(true);
    }
    if HAD_FOCUS.get() || state == AppState::Background {
        set_app_state(state);
    }
}

/// What the user sees of the app. A dialog of the app in front of its window is still the app.
fn state() -> AppState {
    let shown = WINDOW.with_borrow(|window| window.as_ref().and_then(|window| window.surface()));
    let toplevel = shown.and_then(|surface| surface.downcast::<gdk::Toplevel>().ok());
    if toplevel.is_some_and(|toplevel| toplevel.state().contains(gdk::ToplevelState::MINIMIZED)) {
        return AppState::Background;
    }
    let windows = gtk4::Window::list_toplevels();
    let is_active = |window: &gtk4::Widget| window.downcast_ref::<gtk4::Window>().is_some_and(|it| it.is_active());
    if windows.iter().any(is_active) { AppState::Active } else { AppState::Covered }
}

/// Follows the size of texts that people set in the system.
fn follow_text_size() {
    let Some(settings) = gtk4::Settings::default() else { return };
    let tell = |settings: &gtk4::Settings| {
        /// What GTK takes for 1 inch, in 1024ths.
        const USUAL: f64 = 96.0 * 1024.0;
        let set = f64::from(settings.gtk_xft_dpi());
        guard(|| set_text_scale(if set > 0.0 { set / USUAL } else { 1.0 }));
    };
    tell(&settings);
    settings.connect_gtk_xft_dpi_notify(move |settings| tell(settings));
}

/// Follows whether people want things to move.
fn follow_motion() {
    let Some(settings) = gtk4::Settings::default() else { return };
    let tell = |settings: &gtk4::Settings| guard(|| set_reduced_motion(!settings.is_gtk_enable_animations()));
    tell(&settings);
    settings.connect_gtk_enable_animations_notify(tell);
}

/// Runs `work` as soon as GTK is done with what it does now.
fn soon(work: impl FnOnce() + 'static) {
    let mut work = Some(work);
    glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
        work.take().into_iter().for_each(guard);
        glib::ControlFlow::Break
    });
}

// ---------------------------------------------------------------------------
// The theme
// ---------------------------------------------------------------------------

/// Tells GTK's own widgets whether to be dark.
fn prefer(settings: &gtk4::Settings, dark: bool) {
    // Newer versions have this in place of the other one, and warn about that.
    let scheme = settings.find_property("gtk-interface-color-scheme").and_then(|scheme| {
        let all = glib::EnumClass::with_type(scheme.value_type())?;
        all.to_value_by_nick(if dark { "dark" } else { "light" })
    });
    match scheme {
        Some(scheme) => settings.set_property_from_value("gtk-interface-color-scheme", &scheme),
        None => settings.set_gtk_application_prefer_dark_theme(dark),
    }
}

/// Gives GTK's own widgets the colors and the font of the theme, and follows the desktop between
/// light and dark.
fn follow_theme() {
    let Some(settings) = gtk4::Settings::default() else { return };
    let name = settings.gtk_theme_name().unwrap_or_default().to_lowercase();
    let is_dark = settings.is_gtk_application_prefer_dark_theme() || name.ends_with("dark");
    paint::system_dark().set(is_dark);
    ask_desktop();
    effect(move || prefer(&settings, paint::dark()));

    let provider = gtk4::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            // Under what single widgets have of their own.
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION - 1,
        );
    }
    effect(move || {
        let [ground, text, surface, accent, on_accent, danger, line] = [
            Color::Background,
            Color::Text,
            Color::Surface,
            Color::Accent,
            Color::OnAccent,
            Color::Danger,
            Color::Separator,
        ]
        .map(paint::rgba);
        let theme = theme();
        let font =
            theme.font_family().map_or(String::new(), |family| format!("window {{ font-family: \"{family}\"; }}"));
        let rules = format!(
            "{font}
.uxide-glass {{ background: alpha(#007aff, 0.08); }}
.uxide-mark {{ border: 2px solid #ff2d55; }}
.uxide-film {{ background: black; }}
window {{ background-color: {ground}; color: {text}; }}
listview, listview > row {{ background-color: transparent; color: {text}; }}
listview > row:hover {{ background-color: alpha({text}, 0.04); }}
listview > row:active {{ background-color: alpha({text}, 0.08); }}
listview.separators > row:not(.separator) {{ border-bottom-color: {line}; }}
switch:checked {{ background-color: {accent}; background-image: none; border-color: {accent}; }}
checkbutton > check:checked, checkbutton > radio:checked {{ background-color: {accent}; background-image: none;
  border-color: {accent}; color: {on_accent}; }}
scale > trough > highlight, progressbar > trough > progress {{ background-color: {accent}; background-image: none;
  border-color: {accent}; }}
button.suggested-action {{ background-color: {accent}; background-image: none; border-color: {accent}; color: {on_accent}; }}
button.destructive-action:not(.flat) {{ background-color: {danger}; background-image: none; border-color: {danger}; }}
button.flat.destructive-action, .error {{ color: {danger}; }}
.uxide-tabs {{ background-color: {surface}; }}
.title {{ font-weight: bold; }}
"
        );
        #[allow(deprecated, reason = "the function in its place is from GTK 4.12")]
        provider.load_from_data(&rules);
    });
}

/// Asks the desktop whether it is dark, and hears when that changes. Every desktop that has a
/// setting for it answers here.
fn ask_desktop() {
    const NAME: &str = "org.freedesktop.portal.Desktop";
    const GROUP: &str = "org.freedesktop.appearance";
    const KEY: &str = "color-scheme";
    /// The answer for a dark desktop; 0 is for no wish, 2 for light.
    const DARK: u32 = 1;
    fn inner(value: glib::Variant) -> Option<u32> {
        // It stands in one or two envelopes, depending on the function.
        let mut value = value;
        while let Some(content) = value.as_variant() {
            value = content;
        }
        value.get()
    }
    glib::spawn_future_local(async move {
        let flags = gio::DBusProxyFlags::NONE;
        let place = "/org/freedesktop/portal/desktop";
        let proxy = gio::DBusProxy::for_bus_future(
            gio::BusType::Session,
            flags,
            None,
            NAME,
            place,
            "org.freedesktop.portal.Settings",
        );
        // A desktop without portals has no answer, and the theme of GTK stays the guess.
        let Ok(proxy) = proxy.await else { return };
        proxy.connect_local("g-signal", false, |values| {
            let (name, about) = (values[2].get::<String>().ok()?, values[3].get::<glib::Variant>().ok()?);
            if name == "SettingChanged"
                && about.n_children() == 3
                && about.child_value(0).str() == Some(GROUP)
                && about.child_value(1).str() == Some(KEY)
                && let Some(scheme) = inner(about.child_value(2))
            {
                guard(|| paint::system_dark().set(scheme == DARK));
            }
            None
        });
        let question = (GROUP, KEY).to_variant();
        let answer = proxy.call_future("Read", Some(&question), gio::DBusCallFlags::NONE, 2000).await;
        if let Some(scheme) = answer.ok().and_then(|answer| inner(answer.child_value(0))).filter(|scheme| *scheme != 0)
        {
            guard(|| paint::system_dark().set(scheme == DARK));
        }
        // It tells of changes for as long as the app runs.
        std::mem::forget(proxy);
    });
}

// ---------------------------------------------------------------------------
// The platform
// ---------------------------------------------------------------------------

struct Gtk;

fn missing_here(what: &str) -> String {
    format!("{what} not there yet in apps for Linux, see https://github.com/k18k/uxide/issues/140")
}

/// Writes a line to the terminal, but not again for the hundredth row.
fn say(line: String) {
    if SAID.with_borrow_mut(|said| said.insert(line.clone())) {
        eprintln!("uxide: {line}");
    }
}

fn window() -> Option<gtk4::ApplicationWindow> {
    WINDOW.with_borrow(Clone::clone)
}

impl Platform for Gtk {
    fn push(&self, title: String, build: BuildScreen) {
        screens::push(title, build);
    }

    fn pop(&self) {
        screens::pop();
    }

    fn replace(&self, title: String, build: BuildScreen) {
        screens::replace(title, build);
    }

    fn pop_to_root(&self) {
        screens::pop_to_root();
    }

    fn sheet(&self, id: u64, over_cover: bool, build: BuildScreen) {
        screens::sheet(id, over_cover, build);
    }

    fn hold_sheet(&self, id: u64, held: bool) {
        screens::hold_sheet(id, held);
    }

    fn cover(&self, id: u64, build: BuildScreen) {
        screens::cover(id, build);
    }

    fn uncover(&self, id: u64) {
        screens::uncover(id);
    }

    fn dismiss_sheet(&self, id: u64) {
        screens::dismiss_sheet(id);
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        glib::timeout_add_local_once(Duration::from_millis(milliseconds.into()), || guard(done));
    }

    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        let Some(window) = window().filter(WidgetExt::is_mapped) else {
            return self.timeout(16, Box::new(move || done(glib::monotonic_time() as f64 / 1000.0)));
        };
        let done = Cell::new(Some(done));
        window.add_tick_callback(move |_, clock| {
            if let Some(done) = done.take() {
                guard(|| done(clock.frame_time() as f64 / 1000.0));
            }
            glib::ControlFlow::Break
        });
    }

    fn now(&self) -> f64 {
        glib::monotonic_time() as f64 / 1000.0
    }

    fn local_time(&self, at: Option<f64>) -> String {
        let time = match at {
            Some(at) => glib::DateTime::from_unix_local((at / 1000.0).floor() as i64),
            None => glib::DateTime::now_local(),
        };
        time.and_then(|time| time.format("%Y-%m-%dT%H:%M")).map(String::from).unwrap_or_default()
    }

    fn locale(&self) -> String {
        glib::language_names().first().map_or_else(|| "en".to_string(), |name| language_code(name))
    }

    /// Linux has no sheet for sharing, so this offers the text to be copied.
    fn share(&self, text: &str) {
        let Some(window) = window() else { return };
        let (own, copy) = (text.to_string(), untrack(copy_word));
        let words = untrack(words);
        screens::ask(&window, "", text, (&copy, false), Some(&words.cancel), move |copies| {
            if copies {
                Gtk.clipboard_set(&own);
            }
        });
    }

    fn http(&self, request: Request, done: HttpDone) {
        net::send(request, done);
    }

    fn http_to_stop(&self, request: Request, done: HttpDone) -> Box<dyn FnOnce()> {
        Box::new(net::send_to_stop(request, done))
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        let Some(window) = window() else {
            return EARLY.with_borrow_mut(|early| early.push(format!("{}\n{}", dialog.title, dialog.message)));
        };
        let words = untrack(words);
        let action = dialog.action.as_ref().unwrap_or(&words.ok);
        let cancel = confirmed.is_some().then(|| dialog.cancel.as_ref().unwrap_or(&words.cancel).as_str());
        screens::ask(&window, &dialog.title, &dialog.message, (action, dialog.destructive), cancel, move |yes| {
            if let Some(confirmed) = confirmed.filter(|_| yes) {
                confirmed();
            }
        });
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        storage::get(key)
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        storage::set(key, value);
    }

    fn asset(&self, path: &str) -> String {
        // The path is encoded already.
        format!("{}/{path}", gio::File::for_path(pictures::assets()).uri())
    }

    fn folder(&self, kind: Folder) -> Option<PathBuf> {
        Some(storage::folder(kind))
    }

    fn open_url(&self, url: &str) {
        let url = url.to_string();
        gio::AppInfo::launch_default_for_uri_async(
            &url.clone(),
            gio::AppLaunchContext::NONE,
            gio::Cancellable::NONE,
            {
                move |opened| {
                    if let Err(error) = opened {
                        guard(|| Gtk.show_error(&format!("{url} could not be opened: {}", error.message())));
                    }
                }
            },
        );
    }

    fn set_window_title(&self, title: Option<&str>) {
        if let Some(window) = window() {
            window.set_title(Some(title.unwrap_or(&crate::app_info().name)));
        }
    }

    fn close_window(&self) {
        if let Some(window) = window() {
            CLOSES.set(true);
            window.close();
        }
    }

    fn clipboard_set(&self, text: &str) {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text(text);
        }
    }

    fn forget_pictures(&self) {
        net::forget_pictures();
    }

    /// Computers have no motor for it.
    fn haptic(&self) {}

    /// A call without code for Linux goes on with its fallback, or fails without one. Events have
    /// no way to fail, hence the line in the terminal.
    fn has_module(&self, module: &str) -> bool {
        say(missing_here(&format!("the module `{module}` is")));
        false
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        // Only for whoever does not ask `has_module` first.
        panic!("{}", missing_here(&format!("The module `{}` is", call.module)))
    }

    fn show_error(&self, message: &str) {
        let Some(window) = window() else {
            return EARLY.with_borrow_mut(|early| early.push(message.to_string()));
        };
        let ok = untrack(words).ok;
        screens::ask(&window, "Something went wrong", message, (&ok, false), None, |_| {});
    }
}

// For the modules.

/// The window of the app, for dialogs that belong to it.
pub(crate) use paint::measure_text;

pub(crate) fn app_window() -> Option<gtk4::ApplicationWindow> {
    window()
}

/// Asks the user to choose something in `choice`; `done` learns whether they have.
pub(crate) fn ask_for(choice: &impl IsA<gtk4::Widget>, done: impl FnOnce(bool) + 'static) {
    let Some(window) = window() else { return };
    let words = untrack(words);
    screens::ask_with(&window, "", "", Some(choice.upcast_ref()), (&words.ok, false), Some(&words.cancel), done);
}

pub(crate) use net::{headers_of, session};

/// "Copy", from the translations of GTK.
fn copy_word() -> String {
    glib::dgettext(Some("gtk40"), "_Copy").replace('_', "")
}

/// `pl-PL` for the `pl_PL.UTF-8` of a Linux system, and `en` for one without a language.
fn language_code(name: &str) -> String {
    let code = name.split(['.', '@']).next().unwrap_or_default();
    if matches!(code, "" | "C" | "POSIX") { "en".to_string() } else { code.replace('_', "-") }
}

#[cfg(test)]
mod tests {
    use super::language_code;

    #[test]
    fn the_name_of_a_language_in_gtk_becomes_a_code() {
        let codes = ["pl_PL.UTF-8", "de_DE@euro", "fr", "C.UTF-8", "C", ""].map(language_code);
        assert_eq!(codes, ["pl-PL", "de-DE", "fr", "en", "en", "en"]);
    }
}
