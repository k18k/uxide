//! The size of the app's window, for arranging a screen differently on a phone
//! and on a computer.
//!
//! ```
//! use uxide::headless::Headless;
//! use uxide::prelude::*;
//!
//! #[component]
//! fn App() -> impl IntoView {
//!     ux! {
//!         if wide() {
//!             Row { Text { "Sidebar" } Text { "Content" } }
//!         } else {
//!             View { Text { "Content" } }
//!         }
//!     }
//! }
//!
//! let app = Headless::mount(App);
//! assert_eq!(app.texts(), ["Content"]);
//! app.resize(1280, 800);
//! assert_eq!(app.texts(), ["Sidebar", "Content"]);
//! ```

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use crate::platform::platform;
use crate::prop::IntoProp;
use crate::reactive::{Signal, batch, on_cleanup, permanent_signal};
use crate::router;

/// From this width on, in points, there is room for a sidebar.
const WIDE: f64 = 768.0;
/// A window lower than this is a phone held sideways, however wide it is.
const TALL_ENOUGH: f64 = 480.0;

/// The size of the app's window, in points.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowSize {
    pub width: f64,
    pub height: f64,
}

thread_local! {
    static SIZE: OnceCell<Signal<WindowSize>> = const { OnceCell::new() };
    static IS_WIDE: OnceCell<Signal<bool>> = const { OnceCell::new() };
    static TEXT_SCALE: OnceCell<Signal<f64>> = const { OnceCell::new() };
    static LESS_MOTION: OnceCell<Signal<bool>> = const { OnceCell::new() };
    static ACTIVE: OnceCell<Signal<bool>> = const { OnceCell::new() };
    static STATE: OnceCell<Signal<AppState>> = const { OnceCell::new() };
    static KEYBOARD: OnceCell<Signal<bool>> = const { OnceCell::new() };
}

fn size_signal() -> Signal<WindowSize> {
    SIZE.with(|cell| *cell.get_or_init(|| permanent_signal(WindowSize::default())))
}

fn wide_signal() -> Signal<bool> {
    IS_WIDE.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

fn text_scale_signal() -> Signal<f64> {
    TEXT_SCALE.with(|cell| *cell.get_or_init(|| permanent_signal(1.0)))
}

/// What the user sees of the app; see [`app_state`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    /// In front.
    Active,
    /// Still there, but behind something for a moment: Control Center, a
    /// question of the system such as the one for Face ID, or another app beside it.
    Covered,
    /// Not on the screen: the user went to another app, or a browser shows
    /// another tab.
    Background,
}

fn state_signal() -> Signal<AppState> {
    STATE.with(|cell| *cell.get_or_init(|| permanent_signal(AppState::Active)))
}

fn active_signal() -> Signal<bool> {
    ACTIVE.with(|cell| *cell.get_or_init(|| permanent_signal(true)))
}

/// The size of the app's window. Inside an effect or a reactive property,
/// this subscribes to every change, so prefer [`wide`] where it is enough.
pub fn window_size() -> WindowSize {
    size_signal().get()
}

/// Whether there is room for a layout with a sidebar: a computer or a tablet,
/// but not a phone, not even sideways. The window is then at least 768 points
/// wide and 480 high. Reading it subscribes to the moment the answer changes.
pub fn wide() -> bool {
    wide_signal().get()
}

/// How much larger than usual the user wants texts: 1 is the usual size, 2 is
/// twice as large. Texts follow it by themselves. Read it to arrange a screen
/// differently, such as a column instead of a row. Reactive.
pub fn text_scale() -> f64 {
    text_scale_signal().get()
}

/// Reports the size of texts the user has set. Called by a backend.
pub fn set_text_scale(scale: f64) {
    if text_scale_signal().get_untracked() != scale {
        text_scale_signal().set(scale);
    }
}

fn less_motion_signal() -> Signal<bool> {
    LESS_MOTION.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

/// Whether the user asked their system for less motion. `animate`, `appear` and the other
/// movements of Uxide follow it by themselves; read it where the app moves something itself,
/// with [`on_frame`](crate::on_frame) or [`next_frame`](crate::next_frame), and go to the end
/// at once. Reactive.
///
/// ```
/// use uxide::prelude::*;
///
/// /// Moves a needle to its place, or shows it there.
/// async fn turn(angle: Signal<f64>, goal: f64) {
///     let start = next_frame().await;
///     while angle.get() < goal && !reduced_motion() {
///         angle.set(goal * ((next_frame().await - start) / 900.0).min(1.0));
///     }
///     angle.set(goal);
/// }
/// # let angle = signal(0.0);
/// # let app = uxide::headless::Headless::mount(move || { spawn(turn(angle, 90.0)); "" });
/// # app.advance(100);
/// # assert!(angle.get() < 90.0);
/// # app.set_reduced_motion(true);
/// # app.advance(16);
/// # assert_eq!(angle.get(), 90.0);
/// ```
pub fn reduced_motion() -> bool {
    less_motion_signal().get()
}

/// Reports whether the user wants less motion. Called by a backend.
pub fn set_reduced_motion(less: bool) {
    if less_motion_signal().get_untracked() != less {
        hear_reduced_motion(less);
        crate::patches::inside::tell(|| crate::patches::inside::News::LessMotion(less));
    }
}

/// Takes it over from the other half of an app with patches, without telling it again.
pub(crate) fn hear_reduced_motion(less: bool) {
    if less_motion_signal().get_untracked() != less {
        less_motion_signal().set(less);
    }
}

/// Whether the app is in front, as opposed to in the background or behind
/// another app. Reactive: read it in an `effect` to save, pause or load again.
pub fn app_active() -> bool {
    active_signal().get()
}

/// Whether the app is in front, covered for a moment, or in the background.
/// Reactive. An app that locks itself does it for `Background`: a question for
/// Face ID covers the app, so [`app_active`] turns false for that too.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn App() -> impl IntoView {
///     let locked = signal(false);
///     effect(move || if app_state() == AppState::Background { locked.set(true) });
///     ux! { if locked { Text { "Locked" } } else { Text { "Open" } } }
/// }
/// # let app = uxide::headless::Headless::mount(App);
/// # app.set_state(AppState::Covered);
/// # assert_eq!(app.texts(), ["Open"]);
/// # app.set_state(AppState::Background);
/// # assert_eq!(app.texts(), ["Locked"]);
/// ```
pub fn app_state() -> AppState {
    state_signal().get()
}

/// Reports what the user sees of the app. Called by a backend.
pub fn set_app_state(state: AppState) {
    if state_signal().get_untracked() != state {
        crate::reactive::batch(|| {
            state_signal().set(state);
            let active = state == AppState::Active;
            if active {
                crate::permissions::look_again();
            }
            if active_signal().get_untracked() != active {
                active_signal().set(active);
            }
        });
    }
}

fn keyboard_signal() -> Signal<bool> {
    KEYBOARD.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

/// Whether the keyboard covers a part of the screen. Reactive. The layout
/// makes room for it by itself.
pub fn keyboard_visible() -> bool {
    keyboard_signal().get()
}

/// Reports that the keyboard opened or closed. Called by a backend.
pub fn set_keyboard_visible(visible: bool) {
    if keyboard_signal().get_untracked() != visible {
        keyboard_signal().set(visible);
    }
}

type MayClose = Rc<dyn Fn() -> bool>;

thread_local! {
    static CLOSING: RefCell<Vec<(u64, MayClose)>> = const { RefCell::new(Vec::new()) };
    /// The titles of everybody who has set one and is still there.
    static TITLES: RefCell<Vec<(u64, String)>> = const { RefCell::new(Vec::new()) };
    static LAST: Cell<u64> = const { Cell::new(0) };
}

/// The title of the window, for as long as the component that calls this is shown.
/// With a closure it can follow signals: `window_title(move || file.get())`. Without it the title
/// is the name of the app. Phones have none, and in a browser the title of the
/// [`Stack`](crate::Stack) is that of the page.
pub fn window_title<M>(title: impl IntoProp<String, M>) {
    let id = next_id();
    title.into_prop().bind(move |title| {
        TITLES.with_borrow_mut(|all| match all.iter_mut().find(|(own, _)| *own == id) {
            Some((_, own)) => *own = title,
            None => all.push((id, title)),
        });
        show_title();
    });
    on_cleanup(move || {
        let _ = TITLES.try_with(|all| all.borrow_mut().retain(|(own, _)| *own != id));
        show_title();
    });
}

/// The one who came last has the word.
fn show_title() {
    let title = TITLES.try_with(|all| all.borrow().last().map(|(_, title)| title.clone())).ok().flatten();
    // The platform may be gone when the app closes.
    if let Some(platform) = crate::platform::try_platform() {
        platform.set_window_title(title.as_deref());
    }
}

fn next_id() -> u64 {
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// Asks before the window closes, for as long as the component that calls this is
/// shown. If `run` returns `false`, the window stays open: ask the user, and call
/// [`close_window`] when everything is done. Only apps in a window have such a moment; on a
/// phone save when [`app_active()`] becomes false.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Editor() -> impl IntoView {
///     let is_saved = signal(false);
///     before_close(move || {
///         if !is_saved.get_untracked() {
///             confirm("Close without saving?", "The changes will be lost.", close_window);
///         }
///         is_saved.get_untracked()
///     });
///     ux! { Button { on_click: move || is_saved.set(true), "Save" } }
/// }
/// # let app = uxide::headless::Headless::mount(Editor);
/// # assert!(!app.try_to_close());
/// # app.answer_dialog(false);
/// # app.click("Save");
/// # assert!(app.try_to_close());
/// ```
pub fn before_close(run: impl Fn() -> bool + 'static) {
    let id = next_id();
    CLOSING.with_borrow_mut(|all| all.push((id, Rc::new(run))));
    on_cleanup(move || {
        let _ = CLOSING.try_with(|all| all.borrow_mut().retain(|(own, _)| *own != id));
    });
}

/// Closes the window without asking [`before_close`] again. An app for a computer ends with it; on phones
/// and on the web nothing happens.
pub fn close_window() {
    platform().close_window();
}

/// Asks everybody. For backends.
pub fn may_close() -> bool {
    let all: Vec<_> = CLOSING.with_borrow(|all| all.iter().rev().map(|(_, run)| run.clone()).collect());
    all.iter().all(|run| run())
}

/// Closes the keyboard, whichever field has it.
pub fn hide_keyboard() {
    crate::platform::platform().hide_keyboard();
}

/// Reports the window's size. Called by a backend before it mounts the app
/// and whenever the size changes.
pub fn set_window_size(width: f64, height: f64) {
    let size = WindowSize { width, height };
    if size_signal().get_untracked() == size {
        return;
    }
    let is_wide = width >= WIDE && height >= TALL_ENOUGH;
    router::keep_address(|| {
        batch(|| {
            size_signal().set(size);
            if wide_signal().get_untracked() != is_wide {
                wide_signal().set(is_wide);
            }
        });
    });
}
