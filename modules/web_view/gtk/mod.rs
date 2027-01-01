//! WebKitGTK, which is looked for when an app shows its first page.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::rc::Rc;

use uxide::gtk::gtk4;

use glib::translate::{ToGlibPtr as _, from_glib_none};
use gtk4::glib;
use gtk4::prelude::*;
use serde_json::{Value, json};

use crate::gtk::library::library;
use crate::module::{ElementRef, Reply};
use crate::platform::{guard, platform};
use crate::reactive::effect;

type Object = *mut glib::gobject_ffi::GObject;
type Text = *const c_char;

library!(WebKit, "libwebkitgtk-6.0.so.4", {
    fn webkit_web_view_new() -> Object;
    fn webkit_web_view_load_uri(Object, Text);
    fn webkit_web_view_load_html(Object, Text, Text);
    fn webkit_web_view_go_back(Object);
    fn webkit_web_view_reload(Object);
    fn webkit_web_view_get_settings(Object) -> Object;
    fn webkit_web_view_get_user_content_manager(Object) -> Object;
    fn webkit_web_view_evaluate_javascript(Object, Text, isize, Text, Text, *mut c_void, *const c_void, *mut c_void);
    fn webkit_user_content_manager_register_script_message_handler(Object, Text, Text) -> c_int;
    fn webkit_user_content_manager_add_script(Object, *mut c_void);
    fn webkit_user_script_new(Text, c_int, c_int, *const Text, *const Text) -> *mut c_void;
    fn webkit_user_script_unref(*mut c_void);
    fn webkit_navigation_policy_decision_get_navigation_action(Object) -> *mut c_void;
    fn webkit_navigation_action_get_request(*mut c_void) -> Object;
    fn webkit_uri_request_get_uri(Object) -> Text;
    fn webkit_policy_decision_use(Object);
    fn webkit_policy_decision_ignore(Object);
    fn webkit_permission_request_allow(Object);
    fn webkit_permission_request_deny(Object);
});

library!(JavaScript, "libjavascriptcoregtk-6.0.so.1", {
    fn jsc_value_to_string(Object) -> *mut c_char;
});

/// What a page gets, so that it is the same as on the other platforms.
const BRIDGE: &str = "window.uxide = { post(text) { webkit.messageHandlers.uxide.postMessage(String(text)); } };";

struct Page {
    view: glib::WeakRef<gtk4::Widget>,
    /// The answer to the question that is being asked.
    goes: Cell<bool>,
}

thread_local! {
    static PAGES: RefCell<HashMap<u64, Rc<Page>>> = RefCell::default();
}

pub(super) type Tell = Rc<dyn Fn(Value)>;

fn c(text: &str) -> CString {
    // Nothing after a zero could arrive.
    CString::new(text.split('\0').next().unwrap_or_default()).unwrap_or_default()
}

/// Works with the page of an element while it is on the screen.
fn with(element: ElementRef, work: impl FnOnce(&WebKit, Object)) {
    let page = PAGES.with_borrow(|pages| pages.get(&element.id()).cloned());
    if let (Some(view), Ok(web)) = (page.and_then(|page| page.view.upgrade()), WebKit::get()) {
        work(web, view.as_ptr().cast());
    }
}

pub(super) fn run(element: ElementRef, script: String, reply: Reply<()>) {
    with(element, |web, view| {
        let script = c(&script);
        // SAFETY: the view is alive, -1 means that the text ends with a zero, and nobody waits for
        // the answer.
        unsafe {
            (web.webkit_web_view_evaluate_javascript)(
                view,
                script.as_ptr(),
                -1,
                null(),
                null(),
                null_mut(),
                null(),
                null_mut(),
            );
        }
    });
    reply(());
}

pub(super) fn post(element: ElementRef, text: String, reply: Reply<()>) {
    let text = Value::String(text);
    run(element, format!("dispatchEvent(new CustomEvent('uxide', {{ detail: {text} }}))"), reply);
}

pub(super) fn back(element: ElementRef, reply: Reply<()>) {
    // SAFETY: the view is alive.
    with(element, |web, view| unsafe { (web.webkit_web_view_go_back)(view) });
    reply(());
}

pub(super) fn reload(element: ElementRef, reply: Reply<()>) {
    // SAFETY: the view is alive.
    with(element, |web, view| unsafe { (web.webkit_web_view_reload)(view) });
    reply(());
}

pub(super) fn decide(element: ElementRef, _id: u32, go: bool, reply: Reply<()>) {
    // The page waits for it in `ask`.
    if let Some(page) = PAGES.with_borrow(|pages| pages.get(&element.id()).cloned()) {
        page.goes.set(go);
    }
    reply(());
}

/// The widget of a `WebView`. `wanted` follows signals.
pub(super) fn page(
    element: ElementRef,
    first: Option<String>,
    (media, asks): (bool, bool),
    wanted: impl Fn() -> (Option<String>, Option<String>) + 'static,
    tell: Tell,
) -> gtk4::Widget {
    let web = match (WebKit::get(), JavaScript::get()) {
        (Ok(web), Ok(_)) => web,
        (Err(reason), _) | (_, Err(reason)) => {
            // Once the app is there to hear it.
            let text = reason.clone();
            glib::idle_add_local_once(move || guard(|| tell(json!({ "error": reason }))));
            return gtk4::Label::builder().label(text).wrap(true).build().upcast();
        }
    };
    // SAFETY: WebKit runs on the thread of GTK, where this is, and gives a new widget.
    let view: gtk4::Widget = unsafe {
        let made = (web.webkit_web_view_new)();
        from_glib_none(made.cast::<gtk4::ffi::GtkWidget>())
    };
    let own = Rc::new(Page { view: view.downgrade(), goes: Cell::new(true) });
    PAGES.with_borrow_mut(|pages| {
        pages.retain(|_, page| page.view.upgrade().is_some());
        pages.insert(element.id(), own.clone());
    });
    prepare(web, &view, first.as_deref(), media);
    hear(web, &view, &tell);

    let address = Rc::new(RefCell::new(String::new()));
    ask(web, &view, asks, address.clone(), own, &tell);
    allow(web, &view, media);
    let target = view.downgrade();
    effect(move || {
        let (source, html) = wanted();
        let Some(view) = target.upgrade() else { return };
        let view: Object = view.as_ptr().cast();
        address.replace(source.clone().unwrap_or_default());
        // SAFETY: the view is alive, and WebKit copies the texts. A page without an address belongs
        // to no website, so it cannot read what others keep.
        match (html, source) {
            (Some(html), _) => unsafe { (web.webkit_web_view_load_html)(view, c(&html).as_ptr(), null()) },
            (None, Some(source)) => unsafe { (web.webkit_web_view_load_uri)(view, c(&source).as_ptr()) },
            (None, None) => {}
        }
    });
    view
}

fn prepare(web: &WebKit, view: &gtk4::Widget, first: Option<&str>, media: bool) {
    // SAFETY: the view is alive. It owns its settings and the manager, and the manager copies the
    // scripts, so those made here are given back.
    let settings: glib::Object = unsafe {
        let view: Object = view.as_ptr().cast();
        let manager = (web.webkit_web_view_get_user_content_manager)(view);
        (web.webkit_user_content_manager_register_script_message_handler)(manager, c"uxide".as_ptr(), null());
        for script in [Some(BRIDGE), first].into_iter().flatten() {
            // Only in the page itself and not in its frames, and before its own scripts.
            let script = (web.webkit_user_script_new)(c(script).as_ptr(), 1, 0, null(), null());
            (web.webkit_user_content_manager_add_script)(manager, script);
            (web.webkit_user_script_unref)(script);
        }
        from_glib_none((web.webkit_web_view_get_settings)(view))
    };
    // What a version does not have stays off.
    for (name, value) in [
        ("enable-media-stream", media),
        ("enable-webrtc", media),
        ("media-playback-requires-user-gesture", !media),
        ("enable-developer-extras", cfg!(debug_assertions)),
    ] {
        if settings.find_property(name).is_some() {
            settings.set_property(name, value);
        }
    }
}

/// Listens to what the page says and how it loads.
fn hear(web: &WebKit, view: &gtk4::Widget, tell: &Tell) {
    // SAFETY: the view is alive and owns the manager.
    let manager: glib::Object =
        unsafe { from_glib_none((web.webkit_web_view_get_user_content_manager)(view.as_ptr().cast())) };
    let said = tell.clone();
    manager.connect_local("script-message-received::uxide", false, move |values| {
        let value = values.get(1)?.get::<glib::Object>().ok()?;
        let script = JavaScript::get().ok()?;
        // SAFETY: the value is one of JavaScript, and the text belongs to whoever asked for it.
        let text: glib::GString =
            unsafe { glib::translate::from_glib_full((script.jsc_value_to_string)(value.as_ptr())) };
        guard(|| said(json!({ "message": text.as_str() })));
        None
    });
    let has_failed = Rc::new(Cell::new(false));
    let (failed, loaded) = (has_failed.clone(), tell.clone());
    view.connect_local("load-changed", false, move |values| {
        // The enum of WebKit: 0 is the start, 3 the end.
        // SAFETY: the value holds an enum.
        let step = unsafe { glib::gobject_ffi::g_value_get_enum(values[1].to_glib_none().0) };
        match step {
            0 => failed.set(false),
            3 if !failed.get() => guard(|| loaded(json!("load"))),
            _ => {}
        }
        None
    });
    let tell = tell.clone();
    view.connect_local("load-failed", false, move |values| {
        let error = values[3].get::<glib::Error>().ok()?;
        // Going elsewhere before a page has loaded, or not going there, is no failure.
        // SAFETY: the error is alive.
        let code = unsafe { (*error.as_ptr()).code };
        let is_stopped = ["WebKitNetworkError", "WebKitPolicyError"]
            .iter()
            .any(|own| error.domain().as_str() == *own && matches!(code, 302 | 102));
        has_failed.set(true);
        if !is_stopped {
            guard(|| tell(json!({ "error": error.message() })));
        }
        Some(false.to_value())
    });
}

/// Lets the app say where the page may go.
fn ask(
    web: &'static WebKit,
    view: &gtk4::Widget,
    asks: bool,
    address: Rc<RefCell<String>>,
    page: Rc<Page>,
    tell: &Tell,
) {
    let tell = tell.clone();
    view.connect_local("decide-policy", false, move |values| {
        // SAFETY: the value holds an enum.
        let kind = unsafe { glib::gobject_ffi::g_value_get_enum(values[2].to_glib_none().0) };
        // Of the enum of WebKit: 0 goes somewhere, 1 opens a window, 2 is about an answer.
        if kind > 1 {
            return Some(false.to_value());
        }
        let decision = values[1].get::<glib::Object>().ok()?;
        // SAFETY: the decision is one about going somewhere, and its parts live as long as it.
        let url = unsafe {
            let action = (web.webkit_navigation_policy_decision_get_navigation_action)(decision.as_ptr());
            let url = (web.webkit_uri_request_get_uri)((web.webkit_navigation_action_get_request)(action));
            if url.is_null() { String::new() } else { CStr::from_ptr(url).to_string_lossy().into_owned() }
        };
        let is_own = url.starts_with("about:") || *address.borrow() == url;
        let mut goes = true;
        if asks && !is_own {
            page.goes.set(true);
            guard(|| tell(json!({ "navigate": { "id": 0, "url": url } })));
            goes = page.goes.get();
        }
        if kind == 1 && goes {
            // An app has no tabs for it.
            platform().open_url(&url);
            goes = false;
        }
        // SAFETY: the decision is alive and has had no answer yet.
        unsafe {
            if goes {
                (web.webkit_policy_decision_use)(decision.as_ptr());
            } else {
                (web.webkit_policy_decision_ignore)(decision.as_ptr());
            }
        }
        Some(true.to_value())
    });
}

fn allow(web: &'static WebKit, view: &gtk4::Widget, media: bool) {
    view.connect_local("permission-request", false, move |values| {
        let wish = values[1].get::<glib::Object>().ok()?;
        let is_media = wish.type_().name() == "WebKitUserMediaPermissionRequest";
        // SAFETY: it is a wish of the page that has had no answer yet.
        unsafe {
            if media && is_media {
                (web.webkit_permission_request_allow)(wish.as_ptr());
            } else {
                (web.webkit_permission_request_deny)(wish.as_ptr());
            }
        }
        Some(true.to_value())
    });
}
