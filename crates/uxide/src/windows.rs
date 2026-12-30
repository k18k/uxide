//! Windows backend: creates one WinUI 3 view per element, once.
//!
//! | Element         | WinUI 3                                                    |
//! |-----------------|------------------------------------------------------------|
//! | `Text`          | `TextBlock`; the looks of `spans` are not there yet        |
//! | everything else | not there yet: a `TextBlock` that says so                  |
//!
//! It is at its beginning: <https://github.com/k18k/uxide/issues/139> has the plan. What every
//! element has, such as `width` and `opacity`, comes with the layout.
//!
//! The app is one program with one thread for the interface: the message loop of WinUI runs on
//! the main thread and calls Rust closures there, and a signal sets the property of a view with a
//! function call. As on the other platforms, a property that depends on signals gets an effect
//! that sets that one property.
//!
//! `bindings.rs` has the functions of Windows, made by `scripts/windows-bindings` from the
//! descriptions of Microsoft. WinUI wants handlers that could go to another thread, so none of
//! them captures anything of the app: they find it in the `thread_local!`s below.
//!
//! This module is compiled only with `--cfg uxide_desktop`, because a server for Windows has
//! the same target.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_core::Interface;

use crate::language::{is_known, right_to_left};
use crate::module::{Cancel, NativeCall};
use crate::platform::{BuildScreen, Confirmed, Dialog, HttpDone, Platform, Request, guard, set_platform};
use crate::reactive::Scope;
use crate::window::{AppState, set_app_state, set_text_scale, set_window_size};

use bindings::{
    Application, ApplicationInitializationCallback, DispatcherQueue, DispatcherQueueHandler, DispatcherQueueTimer,
    FlowDirection, FrameworkElement, Grid, IAppWindow2, IOverlappedPresenter3, IUISettings2, IWindow2, Panel,
    SizeInt32, UIElement, UISettings, Window, WindowActivationState,
};

#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    clippy::all,
    reason = "it is generated: scripts/windows-bindings"
)]
mod bindings;
mod dialogs;
mod elements;
mod look;
#[doc(hidden)]
pub mod probe;
mod runtime;

pub(crate) use elements::{
    build_button, build_canvas, build_icon, build_image, build_keyed, build_list, build_native, build_spinner,
    build_stack, build_switch, build_tabs, build_text_input,
};

/// What an element becomes, and the app's root.
pub(crate) type Built = UIElement;
pub(crate) type BuiltRoot = UIElement;

/// The window, and what fills it.
#[derive(Clone)]
struct Shown {
    window: Window,
    root: Grid,
}

type Timer = (DispatcherQueueTimer, Box<dyn FnOnce()>);

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    /// What `#[uxide::main]` makes, until WinUI is ready for it.
    static APP_MAIN: Cell<Option<fn()>> = const { Cell::new(None) };
    /// The size of the window at the start, and the smallest one.
    static SIZES: Cell<((i32, i32), (i32, i32))> = const { Cell::new(((1000, 720), (0, 0))) };
    /// The signals and effects of the app.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
    static TIMERS: RefCell<HashMap<u64, Timer>> = RefCell::default();
    static LAST_TIMER: Cell<u64> = const { Cell::new(0) };
    /// What runs as soon as WinUI is done with what it does now.
    static NEXT: RefCell<VecDeque<Box<dyn FnOnce()>>> = const { RefCell::new(VecDeque::new()) };
    /// Tells of the size of texts that people set in the system, for as long as it is there.
    static SETTINGS: RefCell<Option<IUISettings2>> = const { RefCell::new(None) };
    /// Whether the app itself closes the window.
    static CLOSES: Cell<bool> = const { Cell::new(false) };
    /// Whether the user has been in the app.
    static HAD_FOCUS: Cell<bool> = const { Cell::new(false) };
    /// What the terminal has said already.
    static SAID: RefCell<HashSet<String>> = RefCell::default();
}

/// How other threads reach the main one.
static HOME: OnceLock<DispatcherQueue> = OnceLock::new();

/// The value of something that fails only when WinUI is broken or used in a wrong way.
#[track_caller]
fn did<T>(result: windows_core::Result<T>) -> T {
    result.unwrap_or_else(|error| panic!("Windows refused something: {error}"))
}

/// A view as one of the classes that it is made of, whose functions it has too.
fn base<Class: Interface>(view: &impl Interface) -> Class {
    did(view.cast())
}

// ---------------------------------------------------------------------------
// Start and end
// ---------------------------------------------------------------------------

/// How large the window is at first, and how small people can make it: `[desktop]` in `uxide.toml`.
pub fn set_sizes(width: i32, height: i32, min_width: i32, min_height: i32) {
    SIZES.set(((width.max(min_width), height.max(min_height)), (min_width, min_height)));
}

/// Runs the app until its window is closed. `app_main` is what `#[uxide::main]` makes of the
/// function under it. Has to be called on the main thread.
pub fn run(app_main: fn()) -> ExitCode {
    if let Err(message) = runtime::start() {
        runtime::tell(&message);
        return ExitCode::FAILURE;
    }
    APP_MAIN.set(Some(app_main));
    let ended = Application::Start(&ApplicationInitializationCallback::new(|_| {
        let mut is_open = false;
        guard(|| {
            open();
            is_open = true;
        });
        if !is_open {
            // Without a window nobody could end the app. The terminal has the reason already.
            std::process::exit(1);
        }
    }));
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            runtime::tell(&format!("WinUI does not start: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Opens the window with the app.
fn open() {
    // WinUI keeps it, and ends it with the last window.
    did(Application::new());
    let _ = HOME.set(did(DispatcherQueue::GetForCurrentThread()));
    set_platform(Rc::new(Windows));
    crate::tasks::set_call_home(|| call_home(crate::tasks::run_ready));
    // It says which app this is, so it comes before the window.
    if let Some(app_main) = APP_MAIN.take() {
        guard(app_main);
    }

    let window = did(Window::new());
    let root = did(Grid::new());
    did(window.SetTitle(&crate::app_info().name));
    did(window.SetContent(&root));
    let (size, smallest) = SIZES.get();
    set_size(&window, size, smallest);
    set_window_size(size.0.into(), size.1.into());
    follow_window(&window, &root);
    follow_text_size();
    if is_known() && right_to_left() {
        // The app may have other languages than the system.
        did(base::<FrameworkElement>(&root).SetFlowDirection(FlowDirection::RightToLeft));
    }
    SHOWN.set(Some(Shown { window: window.clone(), root: root.clone() }));
    // On its own, so that there is a window also when this fails.
    guard(|| {
        if let Some(app) = crate::take_launched() {
            let ((), scope) = Scope::run(|| {
                look::follow_theme(&window, &root);
                did(did(base::<Panel>(&root).Children()).Append(&elements::build(&app())));
            });
            APP_SCOPE.set(Some(scope));
        }
    });
    did(window.Activate());
}

/// WinUI counts the size of a window in the dots of the screen, and everything in it in points.
fn set_size(window: &Window, size: (i32, i32), smallest: (i32, i32)) {
    // SAFETY: it takes nothing and only reads a setting.
    let dpi = unsafe { bindings::GetDpiForSystem() };
    let dots = |points: i32| (f64::from(points) * f64::from(dpi) / 96.0).round() as i32;
    let own = did(base::<IWindow2>(window).AppWindow());
    did(base::<IAppWindow2>(&own).ResizeClient(SizeInt32 { width: dots(size.0), height: dots(size.1) }));
    if let Ok(presenter) = did(own.Presenter()).cast::<IOverlappedPresenter3>() {
        let least = |points: i32| (points > 0).then(|| dots(points));
        // Since version 1.7 of the Windows App SDK. Before, a window can be made as small as people like.
        did(presenter.SetPreferredMinimumWidth(least(smallest.0)));
        did(presenter.SetPreferredMinimumHeight(least(smallest.1)));
    }
}

/// Keeps `window_size()` and `app_state()` up to date, and asks before the window closes.
fn follow_window(window: &Window, root: &Grid) {
    let root: FrameworkElement = base(root);
    // `into_token`: they are heard for as long as the window is there.
    did(root.SizeChanged(|_, change| {
        guard(|| {
            let size = did(change.ok().and_then(|change| change.NewSize()));
            set_window_size(size.width.into(), size.height.into());
        });
    }))
    .into_token();
    did(root.Loaded(|_, _| guard(dialogs::begin))).into_token();
    did(window.Activated(|_, change| {
        guard(|| {
            let state = did(change.ok().and_then(|change| change.WindowActivationState()));
            if state != WindowActivationState::Deactivated {
                HAD_FOCUS.set(true);
                set_app_state(AppState::Active);
            } else if HAD_FOCUS.get() {
                set_app_state(AppState::Covered);
            }
        });
    }))
    .into_token();
    did(window.VisibilityChanged(|_, change| {
        guard(|| {
            if !did(change.ok().and_then(|change| change.Visible())) {
                set_app_state(AppState::Background);
            } else if HAD_FOCUS.get() {
                // A window that comes back gets the focus after this, if it gets it at all.
                set_app_state(AppState::Covered);
            }
        });
    }))
    .into_token();
    did(window.Closed(|_, closing| {
        // A mistake in there must not keep the window open for ever.
        let mut may = true;
        if !CLOSES.get() {
            guard(|| may = crate::may_close());
        }
        if !may {
            guard(|| did(closing.ok().and_then(|closing| closing.SetHandled(true))));
            return;
        }
        // While WinUI and the signals are still there; later they end in any order.
        guard(|| {
            drop(APP_SCOPE.take());
            dialogs::end();
        });
        for (timer, _) in TIMERS.take().into_values() {
            let _ = timer.Stop();
        }
        drop((NEXT.take(), SETTINGS.take(), SHOWN.take()));
    }))
    .into_token();
}

/// Follows the size of texts that people set in the system.
fn follow_text_size() {
    fn tell() {
        let scale = SETTINGS.with_borrow(|settings| settings.as_ref().and_then(|it| it.TextScaleFactor().ok()));
        guard(|| set_text_scale(scale.unwrap_or(1.0)));
    }
    // Without it texts have their usual size.
    let Ok(settings) = UISettings::new().and_then(|settings| settings.cast::<IUISettings2>()) else { return };
    // Windows tells of it on a thread of its own.
    if let Ok(heard) = settings.TextScaleFactorChanged(|_, _| call_home(tell)) {
        heard.into_token();
    }
    SETTINGS.set(Some(settings));
    tell();
}

/// Runs something on the main thread, from any other. When the app ends, nobody hears it any more.
fn call_home(run: fn()) {
    if let Some(home) = HOME.get() {
        let _ = home.TryEnqueue(&DispatcherQueueHandler::new(move || guard(run)));
    }
}

/// Runs `work` as soon as WinUI is done with what it does now.
fn soon(work: impl FnOnce() + 'static) {
    NEXT.with_borrow_mut(|next| next.push_back(Box::new(work)));
    call_home(|| {
        if let Some(work) = NEXT.with_borrow_mut(VecDeque::pop_front) {
            work();
        }
    });
}

fn shown() -> Option<Shown> {
    SHOWN.with_borrow(Clone::clone)
}

// ---------------------------------------------------------------------------
// The platform
// ---------------------------------------------------------------------------

struct Windows;

fn missing_here(what: &str) -> String {
    format!("{what} not there yet in apps for Windows, see https://github.com/k18k/uxide/issues/139")
}

/// Writes a line to the terminal, but not again for the hundredth row.
fn say(line: String) {
    if SAID.with_borrow_mut(|said| said.insert(line.clone())) {
        eprintln!("uxide: {line}");
    }
}

/// Says that something the user waits for does not happen.
fn refuse(what: &str) {
    Windows.show_error(&missing_here(what));
}

impl Platform for Windows {
    fn push(&self, _title: String, _build: BuildScreen) {
        refuse("Screens to go to are");
    }

    fn pop(&self) {}

    fn replace(&self, _title: String, _build: BuildScreen) {
        refuse("Screens to go to are");
    }

    fn pop_to_root(&self) {}

    fn sheet(&self, _id: u64, _over_cover: bool, _build: BuildScreen) {
        refuse("Sheets are");
    }

    fn cover(&self, _id: u64, _build: BuildScreen) {
        refuse("Covers are");
    }

    fn uncover(&self, _id: u64) {}

    fn dismiss_sheet(&self, _id: u64) {}

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        if milliseconds == 0 {
            return soon(done);
        }
        let Some(home) = HOME.get() else { return };
        let id = LAST_TIMER.get() + 1;
        LAST_TIMER.set(id);
        let timer = did(home.CreateTimer());
        let wait = Duration::from_millis(milliseconds.into());
        did(timer.SetInterval(wait.try_into().unwrap_or(windows_time::TimeSpan::MAX)));
        did(timer.SetIsRepeating(false));
        did(timer.Tick(move |_, _| {
            if let Some((_, done)) = TIMERS.with_borrow_mut(|timers| timers.remove(&id)) {
                guard(done);
            }
        }))
        .into_token();
        did(timer.Start());
        TIMERS.with_borrow_mut(|timers| timers.insert(id, (timer, done)));
    }

    fn now(&self) -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }

    fn local_time(&self, at: Option<f64>) -> String {
        let at = at.unwrap_or_else(|| self.timestamp());
        let time = windows_time::DateTime::from_unix_millis(at.floor() as i64).to_local();
        let (year, month, day) = (time.year(), time.month(), time.day());
        format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}", time.hour(), time.minute())
    }

    fn locale(&self) -> String {
        runtime::language()
    }

    fn share(&self, _text: &str) {
        refuse("Sharing is");
    }

    fn http(&self, _request: Request, done: HttpDone) {
        soon(|| done(Err(missing_here("Requests are"))));
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        dialogs::ask(dialog, confirmed);
    }

    fn storage_get(&self, _key: &str) -> Option<String> {
        say(missing_here("`storage` is"));
        None
    }

    fn storage_set(&self, _key: &str, _value: Option<&str>) {
        say(missing_here("`storage` is"));
    }

    fn asset(&self, path: &str) -> String {
        say(missing_here("Files in `assets` are"));
        path.to_string()
    }

    fn open_url(&self, _url: &str) {
        refuse("Opening addresses is");
    }

    fn set_window_title(&self, title: Option<&str>) {
        if let Some(shown) = shown() {
            did(shown.window.SetTitle(title.unwrap_or(&crate::app_info().name)));
        }
    }

    fn close_window(&self) {
        CLOSES.set(true);
        // The handler that calls this may still use what the end of the window takes away.
        soon(|| {
            if let Some(shown) = shown() {
                did(shown.window.Close());
            }
        });
    }

    fn clipboard_set(&self, _text: &str) {
        refuse("The clipboard is");
    }

    /// Computers have no motor for it.
    fn haptic(&self) {}

    /// A call without code for Windows goes on with its fallback, or fails without one. Events
    /// have no way to fail, hence the line in the terminal.
    fn has_module(&self, module: &str) -> bool {
        say(missing_here(&format!("the module `{module}` is")));
        false
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        // Only for whoever does not ask `has_module` first.
        panic!("{}", missing_here(&format!("The module `{}` is", call.module)))
    }

    fn show_error(&self, message: &str) {
        dialogs::error(message);
    }
}
