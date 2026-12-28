//! Linux backend: creates one GTK 4 widget per element, once.
//!
//! | Element      | GTK                                          |
//! |--------------|----------------------------------------------|
//! | `View`       | vertical `gtk::Box`                          |
//! | `Text`       | `gtk::Label`                                 |
//! | `Button`     | `gtk::Button`                                |
//!
//! It is the first part of a backend, see <https://github.com/k18k/uxide/issues/140>. In
//! place of every other element, and of an `if` or a `for`, stands a note that says so.
//! Of the properties these work: `padding` and `gap` of a `View`; the text, `font_size`,
//! `weight` and `align` of a `Text`; the text, `on_click` and `disabled` of a `Button`. Whoever
//! sets another one reads in the terminal that it does nothing.
//!
//! The app is one program with one thread for the interface: the main loop of GLib runs on
//! the main thread, GTK calls the handler of a `Button` there as a Rust closure, and a
//! signal sets the property of a widget with a function call. As on the other platforms, a
//! property that depends on signals gets an effect that sets that one property.
//!
//! This module is compiled only with `--cfg uxide_desktop`, because a server for Linux has
//! the same target.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, pango};

use crate::language::words;
use crate::late;
use crate::module::{Cancel, NativeCall};
use crate::platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, after, guard, set_platform,
};
use crate::reactive::{Scope, effect};
use crate::theme::{Mode, Theme, theme, theme_mode};
use crate::view::{Align, Edges, Frame, Justify, Node, Padding, Weight};
use crate::window::{AppState, set_app_state, set_window_size};

// For what an app does with its widgets, and for tests.
pub use gtk4;

/// What an element becomes, and the app's root.
pub(crate) type Built = gtk4::Widget;
pub(crate) type BuiltRoot = gtk4::Widget;

thread_local! {
    static WINDOW: RefCell<Option<gtk4::ApplicationWindow>> = const { RefCell::new(None) };
    /// The signals and effects of the app.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
    /// What went wrong before there was a window to say it in.
    static EARLY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Whether the user has been in the app.
    static HAD_FOCUS: Cell<bool> = const { Cell::new(false) };
    /// What the terminal has said already.
    static SAID: RefCell<HashSet<String>> = RefCell::default();
}

// ---------------------------------------------------------------------------
// Start and end
// ---------------------------------------------------------------------------

/// Runs the app until its window is closed. `app_main` is what `#[uxide::main]` makes of the
/// function under it:
///
/// ```ignore
/// #[uxide::main]
/// fn start() {
///     uxide::launch(App);
/// }
///
/// fn main() -> uxide::linux::gtk4::glib::ExitCode {
///     uxide::linux::run(__uxide_main)
/// }
/// ```
///
/// Call it on the main thread.
pub fn run(app_main: fn()) -> glib::ExitCode {
    set_platform(Rc::new(Linux));
    crate::tasks::set_call_home(|| {
        glib::idle_add_full(glib::Priority::DEFAULT, || {
            crate::tasks::run_ready();
            glib::ControlFlow::Break
        });
    });
    // Before the application is made, which needs the id that this sets.
    guard(app_main);

    let application = gtk4::Application::default();
    let id = crate::app_info().id;
    if gio::Application::id_is_valid(&id) {
        application.set_application_id(Some(&id));
    }
    application.connect_activate(|application| guard(|| open(application)));
    // While GTK and the signals are still there; later they end in any order.
    application.connect_shutdown(|_| {
        drop(APP_SCOPE.take());
        drop(WINDOW.take());
    });
    // The arguments belong to the app, not to GTK.
    application.run_with_args::<&str>(&[])
}

/// Opens the window with the app. Somebody who starts the app again gets the same window.
fn open(application: &gtk4::Application) {
    if let Some(window) = WINDOW.with_borrow(Clone::clone) {
        return window.present();
    }
    let window = gtk4::ApplicationWindow::builder()
        .application(application)
        .title(crate::app_info().name)
        .default_width(WIDTH)
        .default_height(HEIGHT)
        .build();
    // Always as large as the inside of the window, whatever margins the app's root has.
    let inside = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    window.set_child(Some(&inside));
    WINDOW.set(Some(window.clone()));
    set_window_size(WIDTH.into(), HEIGHT.into());
    follow_window(&window, &inside);
    // On its own, so that there is a window also when this fails.
    guard(|| {
        if let Some(root) = crate::take_launched() {
            let ((), scope) = Scope::run(|| {
                effect(|| {
                    let is_usual = *theme() == Theme::default() && theme_mode() == Mode::System;
                    if !is_usual {
                        say(missing_here("The theme does nothing: its colors, its font and its mode are"));
                    }
                });
                inside.append(&build_view(&root()));
            });
            APP_SCOPE.set(Some(scope));
        }
    });
    window.present();
    EARLY.take().iter().for_each(|message| Linux.show_error(message));
}

/// The size of a new window.
const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;

/// Keeps `window_size()` and `app_state()` up to date.
fn follow_window(window: &gtk4::ApplicationWindow, inside: &gtk4::Box) {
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

/// Runs `work` as soon as GTK is done with what it does now.
fn soon(work: impl FnOnce() + 'static) {
    glib::idle_add_local_full(glib::Priority::DEFAULT, once(work));
}

/// `work` in a source of the main loop that runs one time.
fn once(work: impl FnOnce() + 'static) -> impl FnMut() -> glib::ControlFlow + 'static {
    let mut work = Some(work);
    move || {
        work.take().into_iter().for_each(guard);
        glib::ControlFlow::Break
    }
}

// ---------------------------------------------------------------------------
// The platform
// ---------------------------------------------------------------------------

struct Linux;

/// Ends a call of something that this backend does not have. In a handler `guard` shows the
/// message in the window.
fn not_yet(what: &str) -> ! {
    panic!("{}", missing_here(what))
}

fn missing_here(what: &str) -> String {
    format!("{what} not there yet in apps for Linux, see https://github.com/k18k/uxide/issues/140")
}

/// Writes a line to the terminal, but not again for the hundredth row.
fn say(line: String) {
    if SAID.with_borrow_mut(|said| said.insert(line.clone())) {
        eprintln!("uxide: {line}");
    }
}

impl Platform for Linux {
    fn push(&self, _title: String, _build: BuildScreen) {
        not_yet("`push` is");
    }

    fn pop(&self) {
        not_yet("`pop` is");
    }

    fn replace(&self, _title: String, _build: BuildScreen) {
        not_yet("`replace` is");
    }

    fn pop_to_root(&self) {
        not_yet("`pop_to_root` is");
    }

    fn sheet(&self, _id: u64, _over_cover: bool, _build: BuildScreen) {
        not_yet("Sheets are");
    }

    fn cover(&self, _id: u64, _build: BuildScreen) {
        not_yet("`cover` is");
    }

    fn uncover(&self, _id: u64) {
        not_yet("`cover` is");
    }

    fn dismiss_sheet(&self, _id: u64) {
        not_yet("Sheets are");
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        glib::timeout_add_local_once(Duration::from_millis(milliseconds.into()), || guard(done));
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

    fn share(&self, _text: &str) {
        not_yet("`share` is");
    }

    fn http(&self, _request: Request, done: HttpDone) {
        // The app expects the answer after this call, as everywhere.
        after(0, || done(Err(missing_here("Requests are"))));
    }

    fn dialog(&self, _dialog: &Dialog, _confirmed: Option<Confirmed>) {
        not_yet("Dialogs are");
    }

    fn storage_get(&self, _key: &str) -> Option<String> {
        not_yet("`storage` is")
    }

    fn storage_set(&self, _key: &str, _value: Option<&str>) {
        not_yet("`storage` is");
    }

    fn asset(&self, _path: &str) -> String {
        not_yet("Files that ship with the app are")
    }

    fn folder(&self, _kind: Folder) -> Option<PathBuf> {
        not_yet("The folders for the app's own files are")
    }

    fn open_url(&self, _url: &str) {
        not_yet("`open_url` is");
    }

    fn open_app_settings(&self) {
        not_yet("`open_app_settings` is");
    }

    fn clipboard_set(&self, _text: &str) {
        not_yet("The clipboard is");
    }

    /// Computers have no motor for it.
    fn haptic(&self) {}

    /// None has code for Linux, so a call goes on with its fallback, or fails without one.
    /// Events have no way to fail, hence the line in the terminal.
    fn has_module(&self, module: &str) -> bool {
        say(missing_here(&format!("the module `{module}` is")));
        false
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        // Only for whoever does not ask `has_module` first.
        not_yet(&format!("The module `{}` is", call.module))
    }

    fn show_error(&self, message: &str) {
        let Some(parent) = WINDOW.with_borrow(Clone::clone) else {
            return EARLY.with_borrow_mut(|early| early.push(message.to_string()));
        };
        let content = column(12, Edges { top: 24.0, bottom: 24.0, start: 24.0, end: 24.0 });
        let text = label(message);
        text.set_selectable(true);
        let close = gtk4::Button::with_label(&words().ok);
        content.append(&text);
        content.append(&close);
        let window = gtk4::Window::builder()
            .title("Something went wrong")
            .transient_for(&parent)
            .modal(true)
            .destroy_with_parent(true)
            .default_width(420)
            .child(&content)
            .build();
        let target = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = target.upgrade() {
                window.close();
            }
        });
        // The user may go to another app from here.
        window.connect_is_active_notify(|_| soon(look_at_state));
        close.grab_focus();
        window.present();
    }
}

/// `pl-PL` for the `pl_PL.UTF-8` of a Linux system, and `en` for one without a language.
fn language_code(name: &str) -> String {
    let code = name.split(['.', '@']).next().unwrap_or_default();
    if matches!(code, "" | "C" | "POSIX") { "en".to_string() } else { code.replace('_', "-") }
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// Says which properties of an element do nothing yet.
fn check(node: &Node) {
    let mut unused: Vec<&str> = Vec::new();
    let mut look = |name, is_set: bool| {
        if is_set {
            unused.push(name);
        }
    };
    // A disabled container is dimmed with `opacity`, which the app did not write.
    let mut is_dimmed = false;
    match node {
        Node::View(view) => {
            is_dimmed = view.disabled.is_some();
            look("background", view.background.is_some());
            look("corner_radius", view.corners() != (0.0, 0.0));
            look("border", view.border != 0.0 || view.borders != Padding::default());
            look("border_color", view.border_color.is_some());
            look("shadow", view.shadow != 0.0);
            look("animate_layout", view.animate_layout.is_some());
            look("align", view.align != Align::Stretch);
            look("justify", view.justify != Justify::Start);
            look("on_click", view.on_click.is_some());
            look("on_long_press", view.on_long_press.is_some());
            look("on_drag", view.on_drag.is_some());
            look("on_pinch", view.on_pinch.is_some());
            look("disabled", view.disabled.is_some());
        }
        Node::Text(text) => {
            look("line_height", text.line_height.is_some());
            look("font", text.font.is_some());
            look("color", text.color.is_some());
            look("max_lines", text.max_lines != 0);
            look("max_scale", text.max_scale.is_some());
            look("selectable", text.selectable);
        }
        Node::Button(_) => {}
        // A note stands in their place.
        _ => return,
    }
    // Without `..`, so that the compiler asks for a new one here.
    let Some(Frame {
        grow,
        width,
        height,
        min_width,
        max_width,
        // In debug builds every element has one. Only modules use it, and they say it themselves.
        element_ref: _,
        opacity,
        offset_x,
        offset_y,
        scale,
        rotate,
        flip,
        spin,
        pulse,
        animate,
        appear,
        disappear,
        label,
        selected,
        menu,
        origin: _,
    }) = node.frame()
    else {
        return;
    };
    look("grow", *grow != 0.0);
    let numbers = [
        ("width", width),
        ("height", height),
        ("min_width", min_width),
        ("max_width", max_width),
        ("offset_x", offset_x),
        ("offset_y", offset_y),
        ("scale", scale),
        ("rotate", rotate),
        ("flip", flip),
        ("spin", spin),
        ("pulse", pulse),
    ];
    numbers.into_iter().for_each(|(name, number)| look(name, number.is_some()));
    look("opacity", opacity.is_some() && !is_dimmed);
    look("animate", animate.is_some());
    look("appear", appear.is_some());
    look("disappear", disappear.is_some());
    look("label", label.is_some());
    look("selected", selected.is_some());
    look("menu", menu.is_some());
    let element = node.name();
    for property in unused {
        say(missing_here(&format!("`{property}` of `{element}` does nothing: it is")));
    }
}

/// Creates the widget for one element and, recursively, its children.
fn build_view(node: &Node) -> gtk4::Widget {
    let _inside = crate::inspect::enter(node);
    check(node);
    match node {
        Node::View(view) => {
            let native = column(view.gap.round() as i32, view.padding.edges());
            view.children.iter().for_each(|child| native.append(&build_view(child)));
            native.upcast()
        }
        Node::Text(text) => build_text(text),
        // Several elements without a container around them, such as the ones of a component.
        Node::Fragment(children) => {
            let native = column(0, Edges::default());
            children.iter().for_each(|child| native.append(&build_view(child)));
            native.upcast()
        }
        Node::Button(element) => late::button(element),
        Node::TextInput(element) => late::text_input(element),
        Node::Switch(element) => late::switch_(element),
        Node::Spinner(element) => late::spinner(element),
        Node::Icon(element) => late::icon(element),
        Node::Canvas(element) => late::canvas(element),
        Node::Image(element) => late::image(element),
        Node::List(element) => late::list(element),
        Node::Native(element) => late::native(element),
        Node::Keyed(element) => late::keyed(element),
        Node::Tabs(element) => late::tabs(element),
        Node::Stack(element) => late::stack(element),
        Node::Dynamic(_) => missing("`if`, `match` and `for` are"),
        Node::Row(_) | Node::ScrollView(_) | Node::Layers(_) | Node::Tab(_) => {
            missing(&format!("`{}` is", node.name()))
        }
    }
}

fn column(gap: i32, padding: Edges) -> gtk4::Box {
    let native = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
    // A box has no space of its own inside. Without a background nobody sees that this is
    // outside.
    native.set_margin_top(padding.top.round() as i32);
    native.set_margin_bottom(padding.bottom.round() as i32);
    native.set_margin_start(padding.start.round() as i32);
    native.set_margin_end(padding.end.round() as i32);
    native
}

/// A text that goes on in another line where it does not fit.
fn label(content: &str) -> gtk4::Label {
    let native = gtk4::Label::new(Some(content));
    native.set_wrap(true);
    native.set_wrap_mode(pango::WrapMode::WordChar);
    native.set_xalign(0.0);
    native
}

fn build_text(text: &crate::Text) -> gtk4::Widget {
    let native = label("");
    let (across, lines) = match text.align {
        Align::Start | Align::Stretch => (0.0, gtk4::Justification::Left),
        Align::Center => (0.5, gtk4::Justification::Center),
        Align::End => (1.0, gtk4::Justification::Right),
    };
    native.set_xalign(across);
    native.set_justify(lines);
    let look = pango::AttrList::new();
    if let Some(size) = text.font_size {
        // GTK counts in points of 1/72 inch on a screen with 96 to the inch. Unlike a size in
        // pixels these grow with the size of texts that people set in the system.
        look.insert(pango::AttrSize::new((size * 72.0 / 96.0 * f64::from(pango::SCALE)).round() as i32));
    }
    if text.weight != Weight::Regular {
        look.insert(pango::AttrInt::new_weight(match text.weight {
            Weight::Regular => pango::Weight::Normal,
            Weight::Medium => pango::Weight::Medium,
            Weight::Semibold => pango::Weight::Semibold,
            Weight::Bold => pango::Weight::Bold,
        }));
    }
    native.set_attributes(Some(&look));
    let target = native.clone();
    text.content.bind(move |content| target.set_text(&content));
    native.upcast()
}

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> gtk4::Widget {
    let native = gtk4::Button::new();
    let target = native.clone();
    button.label.bind(move |label| target.set_label(&label));
    let target = native.clone();
    button.disabled.bind(move |disabled| target.set_sensitive(!disabled));
    if let Some(on_click) = button.on_click.clone() {
        native.connect_clicked(move |_| guard(|| on_click()));
    }
    native.upcast()
}

/// Elements that this backend does not have yet.
macro_rules! missing {
    ($($build:ident: $Element:ty, $what:literal;)*) => {
        $(
            pub(crate) fn $build(_: &$Element) -> gtk4::Widget {
                missing($what)
            }
        )*
    };
}

missing! {
    build_text_input: crate::TextInput, "`TextInput` is";
    build_switch: crate::Switch, "`Switch` is";
    build_spinner: crate::Spinner, "`Spinner` is";
    build_icon: crate::Icon, "`Icon` is";
    build_canvas: crate::Canvas, "`Canvas` is";
    build_image: crate::Image, "`Image` is";
    build_list: crate::List, "`List` is";
    build_native: crate::Native, "`Native` is";
    build_keyed: crate::view::Keyed, "`for` is";
    build_tabs: crate::Tabs, "`Tabs` is";
    build_stack: crate::Stack, "`Stack` is";
}

/// A visible note in place of an element that cannot be shown here.
fn missing(what: &str) -> gtk4::Widget {
    let native = label(&missing_here(what));
    native.add_css_class("error");
    native.upcast()
}

#[cfg(test)]
mod tests {
    use super::language_code;

    #[test]
    fn the_name_of_a_language_in_linux_becomes_a_code() {
        let codes = ["pl_PL.UTF-8", "de_DE@euro", "fr", "C.UTF-8", "C", ""].map(language_code);
        assert_eq!(codes, ["pl-PL", "de-DE", "fr", "en", "en", "en"]);
    }
}
