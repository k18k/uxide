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
//! This module is compiled only with `--cfg uxide_windows`, because a server for Windows has
//! the same target.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use windows_core::{Interface, implement_decl};

use crate::language::{is_known, right_to_left};
use crate::module::{Cancel, NativeCall};
use crate::platform::{BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, guard, set_platform};
use crate::reactive::{Scope, on_cleanup};
use crate::window::{AppState, set_app_state, set_reduced_motion, set_text_scale, set_window_size};

use bindings::{
    Application, ApplicationInitializationCallback, DispatcherQueue, DispatcherQueueHandler, DispatcherQueueTimer,
    FlowDirection, FrameworkElement, Grid, IAppWindow2, IApplicationOverrides, IApplicationOverrides_Impl,
    IOverlappedPresenter3, IUISettings2, IWindow2, IXamlMetadataProvider, IXamlMetadataProvider_Impl, IXamlType,
    LaunchActivatedEventArgs, OverlappedPresenter, OverlappedPresenterState, Panel, PointInt32, SizeInt32, TypeName,
    UIElement, UISettings, Window, WindowActivationState, XamlControlsResources, XamlControlsXamlMetaDataProvider,
    XmlnsDefinition,
};

#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    clippy::all,
    reason = "it is generated: scripts/windows-bindings"
)]
pub(crate) mod bindings;
pub(crate) mod boxes;
pub(crate) mod dialogs;
mod drawing;
pub(crate) mod elements;
pub(crate) mod here;
mod keys;
pub(crate) mod links;
mod lists;
pub(crate) mod look;
pub(crate) mod menus;
mod motion;
pub(crate) mod net;
mod peers;
mod pictures;
#[doc(hidden)]
pub mod probe;
mod reload;
mod runtime;
mod screens;
pub(crate) mod share;
pub(crate) mod storage;
pub(crate) mod touch;

/// WinUI, for [controls of your own](https://k18k.github.io/uxide/guide/windows.html#controls-of-your-own):
/// the classes that Uxide itself uses, and the crate that turns one into another. A control that
/// is not here can come from bindings of your own, made with `windows-bindgen`.
pub mod winui {
    pub use super::bindings::*;
    pub use windows_core;
}

pub use here::Here;

pub(crate) use boxes::Built;
pub(crate) use drawing::{build_canvas, build_icon, measure_text};
pub use elements::NativeView;
pub(crate) use elements::{build_button, build_keyed, build_native, build_spinner, build_switch, build_text_input};
pub(crate) use keys::on_keys;
pub(crate) use lists::build_list;
pub(crate) use pictures::build_image;
pub(crate) use runtime::wide;
pub(crate) use screens::{build_stack, build_tabs};
pub(crate) use share::window_handle;

/// The app's root.
pub(crate) type BuiltRoot = Built;

/// The window, and what fills it.
#[derive(Clone)]
pub(crate) struct Shown {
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
    /// How links start that open the app, such as `notes`.
    static SCHEME: Cell<&'static str> = const { Cell::new("") };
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
    /// The size of the inside in points, unless the window fills the screen.
    static LAST_SIZE: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// Whether the user has been in the app.
    static HAD_FOCUS: Cell<bool> = const { Cell::new(false) };
    /// What the terminal has said already.
    static SAID: RefCell<HashSet<String>> = RefCell::default();
    /// The views of the elements that modules can work with, by their number.
    static ELEMENTS: RefCell<HashMap<u64, UIElement>> = RefCell::default();
}

/// How other threads reach the main one.
static HOME: OnceLock<DispatcherQueue> = OnceLock::new();

/// The value of something that fails only when WinUI is broken or used in a wrong way.
#[track_caller]
pub fn did<T>(result: windows_core::Result<T>) -> T {
    match result {
        Ok(value) => value,
        // Not in a closure, or the message would name this line and not the caller.
        Err(error) => panic!("Windows refused something: {error}"),
    }
}

/// A view as one of the classes that it is made of, whose functions it has too.
pub fn base<Class: Interface>(view: &impl Interface) -> Class {
    did(view.cast())
}

/// Listens for as long as the part of the app that is built now is there. The handler may hold the
/// view that it listens to: it goes with the listening.
pub fn keep(heard: windows_core::EventRevoker) {
    on_cleanup(move || drop(heard));
}

/// A handler for WinUI, which wants one that any thread could call, made of one that may use signals
/// and views. A panic in it shows a message and does not close the app.
pub fn handler(run: impl Fn() + 'static) -> impl Fn() + Send + Sync + 'static {
    let run = Here::new(run);
    move || guard(&*run)
}

/// Runs something each time a view comes into the window.
pub(crate) fn on_loaded(view: &FrameworkElement, run: impl Fn() + 'static) {
    let run = Here::new(run);
    keep(did(view.Loaded(move |_, _| guard(&*run))));
}

/// A text as WinUI takes any value.
pub(crate) fn text_of(text: &str) -> windows_core::IInspectable {
    base(&windows_reference::IReference::from(text))
}

/// Hears what other threads tell, one after the other and on this thread.
pub(crate) fn from_afar<T: Send + 'static>(hear: impl Fn(T) + 'static) -> impl Fn(T) + Send + Sync + 'static {
    let (home, hear) = (crate::tasks::main_thread(), Arc::new(Here::new(hear)));
    move |told| {
        let hear = hear.clone();
        home.run(move || (**hear)(told));
    }
}

/// A name for a file that no other one has.
pub(crate) fn random_name() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    format!("{:016x}", RandomState::new().build_hasher().finish())
}

/// The name under which the system knows the app, for what it shows outside of the window.
pub(crate) fn identity() -> String {
    let info = crate::app_info();
    runtime::register(&info.id, &info.name);
    info.id
}

/// Shows the window to the user, wherever it is.
pub(crate) fn come_to_front() {
    let Some(window) = window_handle() else { return };
    // SAFETY: the window is there for as long as the app.
    unsafe {
        if bindings::IsIconic(window).as_bool() {
            let _ = bindings::ShowWindow(window, bindings::SW_RESTORE);
        }
        let _ = bindings::SetForegroundWindow(window);
    }
}

/// The time since the start, in milliseconds.
fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Whether a key is held down now.
fn is_held(key: bindings::VirtualKey) -> bool {
    // SAFETY: it takes a number and only reads what the keyboard has told this thread.
    unsafe { bindings::GetKeyState(key.0) < 0 }
}

/// The view that an element of the app has become.
pub(crate) fn widget_of(element: crate::ElementRef) -> Option<UIElement> {
    ELEMENTS.with_borrow(|all| all.get(&element.id()).cloned())
}

/// The views of all elements that are there, by their number.
pub(crate) fn all_elements() -> Vec<(u64, UIElement)> {
    ELEMENTS.with_borrow(|all| all.iter().map(|(id, view)| (*id, view.clone())).collect())
}

/// The window as the system sees it.
pub(crate) fn app_window() -> Option<bindings::IAppWindow> {
    Some(base(&did(base::<IWindow2>(&shown()?.window).AppWindow())))
}

/// The view that fills the window.
pub(crate) fn host_window() -> Option<UIElement> {
    Some(base(&shown()?.root))
}

/// The application of WinUI. It asks this for the types of its own controls, which have the look of
/// Windows 11 only with them.
struct App(OnceLock<XamlControlsXamlMetaDataProvider>);

implement_decl! {
    #[compose]
    impl App as App_Impl: [IApplicationOverrides, IXamlMetadataProvider]
}

impl App {
    fn types(&self) -> windows_core::Result<&XamlControlsXamlMetaDataProvider> {
        if self.0.get().is_none() {
            let _ = self.0.set(XamlControlsXamlMetaDataProvider::new()?);
        }
        Ok(self.0.get().expect("it was set a line above"))
    }
}

impl IApplicationOverrides_Impl for App_Impl {
    fn OnLaunched(&self, _: windows_core::Ref<LaunchActivatedEventArgs>) -> windows_core::Result<()> {
        let mut is_open = false;
        guard(|| {
            open();
            is_open = true;
        });
        if !is_open {
            // Without a window nobody could end the app. The terminal has the reason already.
            std::process::exit(1);
        }
        Ok(())
    }
}

impl IXamlMetadataProvider_Impl for App_Impl {
    fn GetXamlType(&self, name: &TypeName) -> windows_core::Result<IXamlType> {
        self.types()?.GetXamlType(name)
    }

    fn GetXamlTypeByFullName(&self, name: &windows_core::HSTRING) -> windows_core::Result<IXamlType> {
        self.types()?.GetXamlTypeByFullName(&name.to_string_lossy())
    }

    fn GetXmlnsDefinitions(&self) -> windows_core::Result<windows_core::Array<XmlnsDefinition>> {
        self.types()?.GetXmlnsDefinitions()
    }
}

// ---------------------------------------------------------------------------
// Start and end
// ---------------------------------------------------------------------------

/// How large the window is at first, and how small people can make it: `[windows]` in `uxide.toml`.
/// And how links to the app start, if it has some.
pub fn set_config(width: i32, height: i32, min_width: i32, min_height: i32, scheme: &'static str) {
    SCHEME.set(scheme);
    SIZES.set(((width.max(min_width), height.max(min_height)), (min_width, min_height)));
}

/// Runs the app until its window is closed. `app_main` is what `#[uxide::main]` makes of the
/// function under it. Has to be called on the main thread.
pub fn run(app_main: fn()) -> ExitCode {
    if let Err(message) = runtime::start()
        && !(runtime::install(&message) && runtime::start().is_ok())
    {
        return ExitCode::FAILURE;
    }
    APP_MAIN.set(Some(app_main));
    let ended = Application::Start(&ApplicationInitializationCallback::new(|_| {
        // WinUI keeps it, and ends it with the last window.
        did(Application::compose(App(OnceLock::new())));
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
    let styles: bindings::ResourceDictionary = base(&did(XamlControlsResources::new()));
    let application = did(Application::Current());
    // A mistake that WinUI finds in its own time. It would end the app without a word.
    did(application.UnhandledException(|_, mistake| {
        if let Some(mistake) = mistake.as_ref() {
            let code = mistake.Exception().unwrap_or_default();
            eprintln!("uxide: WinUI has ended the app: {} ({code:?})", mistake.Message().unwrap_or_default());
        }
    }))
    .into_token();
    did(did(did(application.Resources()).MergedDictionaries()).Append(&styles));
    let _ = HOME.set(did(DispatcherQueue::GetForCurrentThread()));
    set_platform(Rc::new(Windows));
    crate::tasks::set_call_home(|| call_home(crate::tasks::run_ready));
    // It says which app this is, so it comes before the window.
    if let Some(app_main) = APP_MAIN.take() {
        guard(app_main);
    }
    if links::are_taken() {
        std::process::exit(0);
    }
    runtime::identify(&crate::app_info().id);
    // A test is not the app that links are for.
    if !SCHEME.get().is_empty() && std::env::var_os("UXIDE_TEST").is_none() {
        runtime::register_links(SCHEME.get(), &crate::app_info().name);
    }

    let window = did(Window::new());
    let root = did(Grid::new());
    did(window.SetTitle(&crate::app_info().name));
    did(window.SetContent(&root));
    let (usual, smallest) = SIZES.get();
    // A test begins with the same window every time.
    let kept = if std::env::var_os("UXIDE_TEST").is_some() { None } else { crate::storage::get_json(WINDOW_KEY) };
    let (width, height, is_full): (i32, i32, bool) = kept.unwrap_or((usual.0, usual.1, false));
    let size = (width, height);
    LAST_SIZE.set(size);
    set_size(&window, size, smallest);
    if let (true, Some(presenter)) = (is_full, presenter(&window)) {
        did(presenter.Maximize());
    }
    set_window_size(size.0.into(), size.1.into());
    follow_window(&window, &root);
    follow_text_size();
    set_reduced_motion(!motion::moves());
    if is_known() && right_to_left() {
        // The app may have other languages than the system.
        did(base::<FrameworkElement>(&root).SetFlowDirection(FlowDirection::RightToLeft));
    }
    let inside = screens::begin();
    did(did(base::<Panel>(&root).Children()).Append(&inside.element()));
    SHOWN.set(Some(Shown { window: window.clone(), root: root.clone() }));
    if let Some(window) = window_handle() {
        runtime::set_icon(window);
    }
    let resumes = reload::resume();
    // On its own, so that there is a window also when this fails.
    guard(|| {
        if let Some(app) = crate::take_launched() {
            let ((), scope) = Scope::run(|| {
                look::follow_theme(&window, &root);
                screens::show_root(&inside, &app());
            });
            APP_SCOPE.set(Some(scope));
        }
    });
    if let (Some((x, y)), Some(own)) = (resumes, app_window()) {
        // In the same place, and the editor keeps the focus.
        did(own.Move(PointInt32 { x, y }));
        did(own.ShowWithActivation(false));
        crate::platform::finish_reload();
    } else {
        did(window.Activate());
    }
    links::follow();
}

/// Where the size of the window is kept until the next start.
const WINDOW_KEY: &str = "uxide.window";

fn keep_size() {
    if std::env::var_os("UXIDE_TEST").is_none() {
        let presenter = shown().and_then(|shown| presenter(&shown.window));
        let is_full = presenter.is_some_and(|it| did(it.State()) == OverlappedPresenterState::Maximized);
        let (width, height) = LAST_SIZE.get();
        crate::storage::set_json(WINDOW_KEY, &(width, height, is_full));
    }
}

/// What makes the window larger and smaller. A film over the whole screen has another one.
fn presenter(window: &Window) -> Option<OverlappedPresenter> {
    did(did(base::<IWindow2>(window).AppWindow()).Presenter()).cast().ok()
}

/// WinUI counts the size of a window in the dots of the screen, and everything in it in points.
fn set_size(window: &Window, size: (i32, i32), smallest: (i32, i32)) {
    // SAFETY: it takes nothing and only reads a setting.
    let dpi = unsafe { bindings::GetDpiForSystem() };
    let dots = |points: i32| (f64::from(points) * f64::from(dpi) / 96.0).round() as i32;
    // The size that was kept may be from a larger screen, and the usual one may be too large for a
    // small one.
    // SAFETY: it only reads a setting.
    let most = |what| unsafe { bindings::GetSystemMetrics(what) }.max(1);
    let (widest, highest) = (most(bindings::SM_CXFULLSCREEN), most(bindings::SM_CYFULLSCREEN));
    let own = did(base::<IWindow2>(window).AppWindow());
    let size = SizeInt32 { width: dots(size.0).min(widest), height: dots(size.1).min(highest) };
    did(base::<IAppWindow2>(&own).ResizeClient(size));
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
            // Of a window that fills the screen the one before is kept, which it goes back to.
            let presenter = shown().and_then(|shown| presenter(&shown.window));
            if presenter.is_some_and(|it| did(it.State()) == OverlappedPresenterState::Restored) {
                LAST_SIZE.set((size.width.round() as i32, size.height.round() as i32));
            }
        });
    }))
    .into_token();
    did(root.Loaded(|_, _| guard(dialogs::begin))).into_token();
    keys::follow(&base(&root));
    did(window.Activated(|_, change| {
        guard(|| {
            let state = did(change.ok().and_then(|change| change.WindowActivationState()));
            if state != WindowActivationState::Deactivated {
                HAD_FOCUS.set(true);
                // Whoever has changed it comes back from the settings.
                set_reduced_motion(!motion::moves());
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
            keep_size();
            screens::end();
            drop(APP_SCOPE.take());
            dialogs::end();
            motion::end();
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

/// Does something that takes the user's time on a thread of its own, and goes on here with what comes
/// of it.
pub(crate) fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    let (home, done) = (crate::tasks::main_thread(), Here::new(Cell::new(Some(done))));
    std::thread::spawn(move || {
        let made = work();
        home.run(move || {
            if let Some(done) = done.take() {
                done(made);
            }
        });
    });
}

/// Runs `work` as soon as WinUI is done with what it does now.
pub(crate) fn soon(work: impl FnOnce() + 'static) {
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

impl Platform for Windows {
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

    fn hide_keyboard(&self) {
        screens::leave_focus();
    }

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
        now()
    }

    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        let done = Cell::new(Some(done));
        motion::on_tick(move |time| {
            if let Some(done) = done.take() {
                done(time);
            }
            false
        });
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

    fn share(&self, text: &str) {
        share::share(text);
    }

    fn http(&self, request: Request, done: HttpDone) {
        let _stop = net::send(request, done);
    }

    fn http_to_stop(&self, request: Request, done: HttpDone) -> Box<dyn FnOnce()> {
        Box::new(net::send(request, done))
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        dialogs::ask(dialog, confirmed);
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        storage::get(key)
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        storage::set(key, value);
    }

    fn asset(&self, path: &str) -> String {
        // The path is encoded already.
        format!("{}/{path}", net::address_of(&pictures::assets()))
    }

    fn folder(&self, kind: Folder) -> Option<PathBuf> {
        Some(storage::folder(kind))
    }

    fn open_url(&self, url: &str) {
        share::open(url);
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

    fn clipboard_set(&self, text: &str) {
        share::copy(text);
    }

    fn forget_pictures(&self) {
        net::forget_pictures();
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
