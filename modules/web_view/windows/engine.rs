//! WebView2, the engine for web pages that is a part of Windows 11. Its interfaces are used as they
//! stand in Microsoft's `WebView2.h`: the usual way needs two libraries beside the app.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR};

use crate::platform::{guard, platform};
use crate::windows::bindings::{CoTaskMemFree, HWND, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW, RECT};
use crate::windows::net::words_of;
use crate::windows::wide;

const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);

/// An object of the engine. Its functions are called by their place in the header, counted from 0
/// with the three of `IUnknown`.
#[derive(Clone)]
pub(super) struct Object(IUnknown);

/// Calls the function at a place, with the types that the header gives it.
macro_rules! call {
    ($object:expr, $place:expr $(, $value:expr => $kind:ty)*) => {{
        let raw = $object.0.as_raw();
        let table = *raw.cast::<*const *const c_void>();
        let function: unsafe extern "system" fn(*mut c_void $(, $kind)*) -> HRESULT = std::mem::transmute(*table.add($place));
        function(raw $(, $value)*)
    }};
}

impl Object {
    /// One that the engine lends for the time of a call.
    ///
    /// # Safety
    ///
    /// `raw` is null or an object of the engine.
    unsafe fn lent(raw: *mut c_void) -> Option<Object> {
        // SAFETY: this counts it once more, and gives that back when it is dropped.
        unsafe { IUnknown::from_raw_borrowed(&raw).map(|object| Object(object.clone())) }
    }

    /// The same object with the functions of a newer version, if this engine has it.
    fn as_other(&self, kind: GUID) -> Option<Object> {
        let mut other = null_mut();
        // SAFETY: the place is valid, and what comes back is counted for the caller.
        unsafe { self.0.query(&kind, &mut other).is_ok().then(|| Object(IUnknown::from_raw(other))) }
    }

    /// Runs one of the functions that take nothing.
    ///
    /// # Safety
    ///
    /// The function at this place takes nothing.
    unsafe fn run(&self, place: usize) {
        // SAFETY: the caller knows the function.
        let _ = unsafe { call!(self, place) };
    }

    /// # Safety
    ///
    /// The function at this place takes a `BOOL`.
    unsafe fn set(&self, place: usize, value: bool) {
        // SAFETY: the caller knows the function.
        let _ = unsafe { call!(self, place, i32::from(value) => i32) };
    }

    /// # Safety
    ///
    /// The function at this place takes a place for a number of 32 bits.
    unsafe fn number(&self, place: usize) -> i32 {
        let mut number = 0;
        // SAFETY: the caller knows the function, and the place is valid.
        let _ = unsafe { call!(self, place, &mut number => *mut i32) };
        number
    }

    /// # Safety
    ///
    /// The function at this place takes a place for a text, which it leaves to the caller.
    unsafe fn text(&self, place: usize) -> String {
        let mut text = PWSTR::null();
        // SAFETY: the caller knows the function. The text ends with a zero, and is given back once.
        unsafe {
            if call!(self, place, &mut text => *mut PWSTR).is_err() || text.is_null() {
                return String::new();
            }
            let copy = text.to_string().unwrap_or_default();
            CoTaskMemFree(text.0.cast());
            copy
        }
    }

    /// Listens for something, for as long as the object is there.
    ///
    /// # Safety
    ///
    /// The function at this place adds a handler that gets the sender and an object.
    unsafe fn listen(&self, place: usize, kind: GUID, run: impl Fn(Object) + 'static) {
        let handler = handler(kind, move |_, about| {
            // SAFETY: the engine lends the object for the time of the call.
            if let Some(about) = unsafe { Object::lent(about) } {
                run(about);
            }
        });
        let mut token = 0;
        // SAFETY: the caller knows the function. The engine counts the handler for itself.
        let _ = unsafe { call!(self, place, handler.as_raw() => *mut c_void, &mut token => *mut i64) };
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// All handlers of the engine have one function with two values.
#[repr(C)]
struct Handler {
    table: &'static Table,
    count: AtomicU32,
    kind: GUID,
    run: Box<dyn Fn(usize, *mut c_void)>,
}

#[repr(C)]
struct Table {
    query: unsafe extern "system" fn(*mut Handler, *const GUID, *mut *mut c_void) -> HRESULT,
    add: unsafe extern "system" fn(*mut Handler) -> u32,
    release: unsafe extern "system" fn(*mut Handler) -> u32,
    invoke: unsafe extern "system" fn(*mut Handler, usize, *mut c_void) -> HRESULT,
}

static TABLE: Table = Table { query, add, release, invoke };

unsafe extern "system" fn query(this: *mut Handler, kind: *const GUID, answer: *mut *mut c_void) -> HRESULT {
    // SAFETY: COM calls this with an object that is alive and with valid places.
    unsafe {
        if *kind != IUnknown::IID && *kind != (*this).kind {
            *answer = null_mut();
            return E_NOINTERFACE;
        }
        *answer = this.cast();
        add(this);
    }
    HRESULT(0)
}

unsafe extern "system" fn add(this: *mut Handler) -> u32 {
    // SAFETY: the object is alive.
    unsafe { (*this).count.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut Handler) -> u32 {
    // SAFETY: the object is alive, and nobody uses it after the last call.
    unsafe {
        let left = (*this).count.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this));
        }
        left
    }
}

unsafe extern "system" fn invoke(this: *mut Handler, first: usize, second: *mut c_void) -> HRESULT {
    // SAFETY: the object is alive.
    let own = unsafe { &*this };
    guard(|| (own.run)(first, second));
    HRESULT(0)
}

/// The engine calls it on the thread that has made the page, which is the main one.
fn handler(kind: GUID, run: impl Fn(usize, *mut c_void) + 'static) -> IUnknown {
    let own = Box::new(Handler { table: &TABLE, count: AtomicU32::new(1), kind, run: Box::new(run) });
    // SAFETY: it begins with the functions of `IUnknown` and is counted once.
    unsafe { IUnknown::from_raw(Box::into_raw(own).cast()) }
}

/// The same for what is done once and gives an object, or says why not.
fn once(kind: GUID, done: impl FnOnce(Result<Object, String>) + 'static) -> IUnknown {
    let done = std::cell::Cell::new(Some(done));
    handler(kind, move |code, made| {
        let Some(done) = done.take() else { return };
        let code = HRESULT(code as i32);
        // SAFETY: the engine lends the object for the time of the call.
        done(match unsafe { Object::lent(made) } {
            Some(made) if code.is_ok() => Ok(made),
            _ => Err(words_of(&windows_core::Error::from_hresult(code))),
        });
    })
}

// ---------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------

type Waiting = Box<dyn FnOnce(Result<Object, String>)>;

#[derive(Default)]
enum Engine {
    #[default]
    Off,
    Starts(Vec<Waiting>),
    Runs(Object),
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::default();
}

/// Where the engine is: with the browser Edge, or in Windows itself.
fn library() -> Option<PathBuf> {
    let part = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let inside = |folder: &Path| folder.join("EBWebView").join(part).join("EmbeddedBrowserWebView.dll");
    let version = |folder: &Path| -> Option<Vec<u32>> {
        folder.file_name()?.to_str()?.split('.').map(|number| number.parse().ok()).collect()
    };
    let edge = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Microsoft/EdgeWebView/Application");
    let all = std::fs::read_dir(edge).into_iter().flatten().flatten().map(|entry| entry.path());
    let newest =
        all.filter(|folder| inside(folder).is_file()).filter_map(|folder| Some((version(&folder)?, folder))).max();
    let own = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/Microsoft-Edge-WebView");
    let found = newest.map_or(own, |(_, folder)| folder);
    Some(inside(&found)).filter(|file| file.is_file())
}

fn start(done: Waiting) {
    let is_first = ENGINE.with_borrow_mut(|engine| match engine {
        Engine::Starts(waiting) => {
            waiting.push(done);
            false
        }
        _ => {
            *engine = Engine::Starts(vec![done]);
            true
        }
    });
    if is_first && let Err(reason) = begin() {
        finish(Err(reason));
    }
}

fn with_engine(done: impl FnOnce(Result<Object, String>) + 'static) {
    let running = ENGINE.with_borrow(|engine| match engine {
        Engine::Runs(engine) => Some(engine.clone()),
        _ => None,
    });
    match running {
        Some(engine) => done(Ok(engine)),
        None => start(Box::new(done)),
    }
}

fn finish(made: Result<Object, String>) {
    let now = made.as_ref().map_or(Engine::Off, |engine| Engine::Runs(engine.clone()));
    if let Engine::Starts(waiting) = ENGINE.replace(now) {
        waiting.into_iter().for_each(|done| done(made.clone()));
    }
}

fn begin() -> Result<(), String> {
    type Create = unsafe extern "system" fn(i32, i32, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
    let file = library().ok_or("The WebView2 Runtime, which is a part of Windows 11, is not on this computer")?;
    let name = wide(&file.to_string_lossy().replace('/', "\\"));
    // SAFETY: the name is a full path in a folder that only the system writes to, and ends with a zero.
    let library = unsafe { LoadLibraryExW(PCWSTR(name.as_ptr()), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH as u32) };
    let create = (!library.is_null())
        .then(|| crate::library::find(library.cast(), "CreateWebViewEnvironmentWithOptionsInternal"))
        .flatten()
        .ok_or("The WebView2 Runtime of this computer cannot be used")?;
    // SAFETY: the function with this name has this type; Microsoft's own loader calls it like this.
    let create = unsafe { std::mem::transmute::<*mut c_void, Create>(create) };
    // Cookies and what else pages keep.
    let folder = platform().folder(crate::Folder::Data).unwrap_or_else(std::env::temp_dir).join("WebView");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let folder = wide(&folder.to_string_lossy().replace('/', "\\"));
    let ready = once(GUID::from_u128(0x4e8a3389_c9d8_4bd2_b6b5_124fee6cc14d), finish);
    // SAFETY: the texts end with a zero and outlive the call. 1 looks for a running engine, 0 is the
    // kind that is installed, and null stands for the usual options.
    let begun = unsafe { create(1, 0, PCWSTR(folder.as_ptr()), null_mut(), ready.as_raw()) };
    begun.ok().map_err(|error| words_of(&error))
}

// ---------------------------------------------------------------------------
// One page
// ---------------------------------------------------------------------------

/// A page in a window of the system.
#[derive(Clone)]
pub(super) struct Web {
    controller: Object,
    view: Object,
}

/// What a page tells. `Goes` and `Opens` want to know whether they may.
pub(super) enum Event {
    Goes(String),
    Opens(String),
    Loaded,
    Failed(&'static str),
    Said(String),
    /// The focus goes on behind the page, or before it.
    Leaves {
        forward: bool,
    },
}

/// Makes a page that fills nothing yet. `scripts` run in every page before its own ones. `hear`
/// answers whether a page may go somewhere.
pub(super) fn open(
    window: HWND,
    scripts: Vec<String>,
    media: bool,
    hear: impl Fn(Event) -> bool + 'static,
    done: impl FnOnce(Result<Web, String>) + 'static,
) {
    // A number, because a pointer does not say how long it is good for.
    let window = window as usize;
    with_engine(move |engine| {
        let engine = match engine {
            Ok(engine) => engine,
            Err(reason) => return done(Err(reason)),
        };
        let made = once(GUID::from_u128(0x6c4819f3_c9b7_4260_8127_c9f5bde7f68c), move |controller| {
            let web = controller.and_then(Web::new);
            match web {
                Ok(web) => {
                    web.prepare(media, hear);
                    web.clone().add_scripts(scripts.into_iter(), move || done(Ok(web)));
                }
                Err(reason) => done(Err(reason)),
            }
        });
        // SAFETY: `CreateCoreWebView2Controller`. A window that is gone makes it fail, and that is told.
        let _ = unsafe { call!(engine, 3, window as HWND => HWND, made.as_raw() => *mut c_void) };
    });
}

impl Web {
    fn new(controller: Object) -> Result<Web, String> {
        let mut view = null_mut();
        // SAFETY: `get_CoreWebView2`, which gives an object that is counted for the caller.
        unsafe {
            call!(controller, 25, &mut view => *mut *mut c_void).ok().map_err(|error| words_of(&error))?;
            Ok(Web { controller, view: Object(IUnknown::from_raw(view)) })
        }
    }

    fn prepare(&self, media: bool, hear: impl Fn(Event) -> bool + 'static) {
        let hear = std::rc::Rc::new(hear);
        let own = || hear.clone();
        let view = &self.view;
        // SAFETY: the places and types are those of `ICoreWebView2`, `ICoreWebView2Controller`,
        // `ICoreWebView2Settings` and of what the events bring along.
        unsafe {
            let mut settings = null_mut();
            if call!(view, 3, &mut settings => *mut *mut c_void).is_ok() {
                let settings = Object(IUnknown::from_raw(settings));
                // The line with the address of a link, and the tools for developers.
                settings.set(10, false);
                settings.set(12, cfg!(debug_assertions));
            }
            // The engine begins with an empty page of its own, which is not for the app to hear of.
            let begun = std::rc::Rc::new(std::cell::Cell::new(0_i64));
            let last = begun.clone();
            let tell = own();
            view.listen(7, GUID::from_u128(0x9adbe429_f36d_432b_9ddc_f8881fbd76e3), move |about| {
                // `get_NavigationId`
                let _ = call!(about, 9, last.as_ptr() => *mut i64);
                if !tell(Event::Goes(about.text(3))) {
                    // `put_Cancel`
                    about.set(8, true);
                }
            });
            let tell = own();
            view.listen(15, GUID::from_u128(0xd33a35bf_1c49_4f98_93ab_006e0533fe1c), move |about| {
                let mut own = 0_i64;
                let _ = call!(about, 5, &mut own => *mut i64);
                if own != begun.get() {
                    return;
                }
                // A page that says "not found" is a page too, as on the other platforms.
                let more = about.as_other(GUID::from_u128(0xfdf8b738_ee1e_4db2_a329_8d7d7b74d792));
                // `get_HttpStatusCode`
                let has_answer = more.is_some_and(|more| more.number(6) != 0);
                if about.number(3) != 0 || has_answer {
                    tell(Event::Loaded);
                } else if about.number(4) != STOPPED {
                    tell(Event::Failed(reason(about.number(4))));
                }
            });
            view.listen(23, GUID::from_u128(0x15e1c6a3_c72a_4df3_91d7_d097fbec6bfd), move |about| {
                let is_media = matches!(about.number(4), 1 | 2);
                // `put_State`: 1 allows, 2 does not.
                let _ = call!(about, 7, if media && is_media { 1 } else { 2 } => i32);
            });
            let tell = own();
            view.listen(34, GUID::from_u128(0x57213f19_00e6_49fa_8e07_898ea01ecbd2), move |about| {
                tell(Event::Said(about.text(5)));
            });
            let tell = own();
            view.listen(44, GUID::from_u128(0xd4c185fe_c81c_4989_97af_2d3fa7ab5651), move |about| {
                // `put_Handled`: an app has no tabs for it.
                about.set(6, true);
                tell(Event::Opens(about.text(3)));
            });
            let tell = own();
            self.controller.listen(13, GUID::from_u128(0x69035451_6dc7_4cb8_9bce_b2bd70ad289f), move |about| {
                // 1 goes to the next element, 2 to the one before.
                tell(Event::Leaves { forward: about.number(3) != 2 });
                about.set(5, true);
            });
        }
    }

    /// One after the other, and `done` once the engine has all of them.
    fn add_scripts(self, mut scripts: std::vec::IntoIter<String>, done: impl FnOnce() + 'static) {
        let Some(script) = scripts.next() else { return done() };
        let done: Box<dyn FnOnce()> = Box::new(done);
        self.clone().add_script(&script, move || self.add_scripts(scripts, done));
    }

    fn add_script(self, script: &str, done: impl FnOnce() + 'static) {
        let (script, done) = (wide(script), std::cell::Cell::new(Some(done)));
        let added = handler(GUID::from_u128(0xb99369f3_9b11_47b5_bc6f_8e7895fcea17), move |_, _| {
            if let Some(done) = done.take() {
                done();
            }
        });
        // SAFETY: `AddScriptToExecuteOnDocumentCreated`, with a text that ends with a zero.
        let _ = unsafe { call!(self.view, 27, PCWSTR(script.as_ptr()) => PCWSTR, added.as_raw() => *mut c_void) };
    }

    /// Whether this is an address at all.
    pub(super) fn go(&self, url: &str) -> bool {
        let url = wide(url);
        // SAFETY: `Navigate`, with a text that ends with a zero.
        unsafe { call!(self.view, 5, PCWSTR(url.as_ptr()) => PCWSTR).is_ok() }
    }

    pub(super) fn show(&self, html: &str) -> bool {
        let html = wide(html);
        // SAFETY: `NavigateToString`, the same.
        unsafe { call!(self.view, 6, PCWSTR(html.as_ptr()) => PCWSTR).is_ok() }
    }

    pub(super) fn run(&self, script: &str) {
        let script = wide(script);
        // SAFETY: `ExecuteScript`. Nobody waits for the answer.
        let _ = unsafe { call!(self.view, 29, PCWSTR(script.as_ptr()) => PCWSTR, null_mut() => *mut c_void) };
    }

    pub(super) fn reload(&self) {
        // SAFETY: `Reload` takes nothing.
        unsafe { self.view.run(31) }
    }

    pub(super) fn back(&self) {
        // SAFETY: `GoBack` takes nothing.
        unsafe { self.view.run(40) }
    }

    /// Where the page is in its window, in dots.
    pub(super) fn place(&self, place: RECT) {
        // SAFETY: `put_Bounds`.
        let _ = unsafe { call!(self.controller, 6, place => RECT) };
    }

    /// One that nobody sees rests.
    pub(super) fn set_visible(&self, visible: bool) {
        // SAFETY: `put_IsVisible`.
        unsafe { self.controller.set(4, visible) }
    }

    pub(super) fn focus(&self) {
        // SAFETY: `MoveFocus`; 0 says that the app has moved it.
        let _ = unsafe { call!(self.controller, 12, 0 => i32) };
    }

    /// The window has moved, which menus of the page want to know.
    pub(super) fn has_moved(&self) {
        // SAFETY: `NotifyParentWindowPositionChanged` takes nothing.
        unsafe { self.controller.run(23) }
    }

    pub(super) fn close(&self) {
        // SAFETY: `Close` takes nothing.
        unsafe { self.controller.run(24) }
    }
}

/// The app itself, or the user, has gone elsewhere before the page was there.
const STOPPED: i32 = 14;

/// Why a page has not loaded, by the numbers of `COREWEBVIEW2_WEB_ERROR_STATUS`.
fn reason(status: i32) -> &'static str {
    match status {
        1..=5 => "The certificate of the website is not valid",
        6 | 12 => "The website cannot be reached",
        7 => "The website did not answer in time",
        8 => "The website gave an answer that is none",
        9 | 10 => "The connection was lost",
        11 => "There is no connection to the internet",
        13 => "There is no website with this name",
        15 => "The website sends the browser in circles",
        _ => "The page could not be loaded",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_has_the_engine_for_web_pages() {
        assert!(library().is_some());
    }

    #[test]
    fn a_handler_ends_with_its_last_owner() {
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        let own = count.clone();
        let made = handler(GUID::from_u128(7), move |first, _| own.set(own.get() + first));
        let other = made.clone();
        drop(made);
        // SAFETY: the fourth function of a handler takes two values.
        let _ = unsafe { call!(Object(other.clone()), 3, 5 => usize, null_mut() => *mut c_void) };
        assert_eq!((count.get(), std::rc::Rc::strong_count(&count)), (5, 2));
        drop(other);
        assert_eq!(std::rc::Rc::strong_count(&count), 1);
    }
}
