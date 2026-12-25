//! Android backend: creates one Android view per element, once.
//!
//! | Element      | Android                                      |
//! |--------------|----------------------------------------------|
//! | `View`       | vertical `LinearLayout`                      |
//! | `Row`        | horizontal `LinearLayout`                    |
//! | `ScrollView` | `ScrollView` holding a vertical layout       |
//! | `Text`       | `TextView`                                   |
//! | `Button`     | tappable `TextView`                          |
//! | `TextInput`  | `EditText`                                   |
//! | `Image`      | `ImageView`                                  |
//! | `Switch`     | `Switch`                                     |
//! | `Spinner`    | `ProgressBar`                                |
//! | `Icon`       | a view that draws the path                   |
//! | `List`       | `ListView`, which reuses its rows            |
//! | `Tabs`       | pages with a bar of buttons                  |
//! | `Stack`      | screens with a title bar and a back button   |
//!
//! The views are created by a small Kotlin class, `dev.uxide.Bridge`, that
//! ships in the generated Android project. This module calls it through JNI
//! with a handful of functions (create, set, add, listen, act) and receives
//! events back. As on the other platforms, a property that depends on signals
//! gets an effect that sets that one property; nothing is rebuilt or diffed.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jdouble, jint, jlong, jobject};
use jni::{JNIEnv, JavaVM, NativeMethod};

use crate::icon::{Segment, parse_path};
use crate::module::{Cancel, NativeCall};
use crate::platform::{BuildScreen, Confirmed, HttpDone, Platform, Request, Response, guard, set_platform};
use crate::reactive::{Scope, Signal, effect, hot, on_cleanup, permanent_signal, signal};
use crate::theme::{Mode, theme, theme_mode};
use crate::view::{Align, Appear, Color, ContentType, Frame, Justify, Keyboard, KeyedRows, List, Native, Node, Prop};
use crate::window::{set_app_active, set_window_size, wide};

/// A custom element on Android: the name of a `View` subclass in the app
/// (with a `(Context)` constructor), and what to do with it once created.
#[derive(Clone)]
pub struct NativeView {
    class: String,
    setup: Option<Setup>,
}

/// Prepares a custom element once it exists.
type Setup = Rc<dyn Fn(&View)>;

impl Native {
    /// Sets what this element is on Android: a `View` subclass written in
    /// Kotlin or Java, by its full class name. `setup` runs once with the
    /// created view; use [`set_value`] and [`on_value`] in it to exchange a
    /// number with the element.
    pub fn android(mut self, class: &str, setup: impl Fn(&View) + 'static) -> Self {
        self.android = Some(NativeView { class: class.to_string(), setup: Some(Rc::new(setup)) });
        self
    }
}

/// An Android view owned by the Rust side.
#[derive(Clone)]
pub struct View(GlobalRef);

/// Calls `setValue(double)` on a custom element.
pub fn set_value(view: &View, value: f64) {
    set(view, "value", None, value);
}

/// Runs `handler` when a custom element reports a number with
/// `Bridge.emit(view, value)`.
pub fn on_value(view: &View, handler: impl Fn(f64) + 'static) {
    listen(view, "value", on_event(move |_, value| handler(value)));
}

static VM: OnceLock<JavaVM> = OnceLock::new();
static BRIDGE: OnceLock<GlobalRef> = OnceLock::new();
static APP_MAIN: OnceLock<fn()> = OnceLock::new();

type Handler = Rc<dyn Fn(Option<String>, f64)>;

struct Rows {
    build: Option<Rc<dyn Fn(Signal<usize>) -> Node>>,
    /// The reusable rows: the index each shows, and the scope that owns it.
    rows: HashMap<u64, (Signal<usize>, Scope)>,
}

thread_local! {
    static NEXT_ID: RefCell<u64> = const { RefCell::new(1) };
    static HANDLERS: RefCell<HashMap<u64, Handler>> = RefCell::default();
    static REQUESTS: RefCell<HashMap<u64, HttpDone>> = RefCell::default();
    static LISTS: RefCell<HashMap<u64, Rows>> = RefCell::default();
    /// The signals and effects of pushed screens and sheets, by their id.
    static SCREENS: RefCell<HashMap<u64, Scope>> = RefCell::default();
    /// The signals and effects of the screens created at launch.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
    /// Whether the device is in dark appearance.
    static SYSTEM_DARK: OnceCell<Signal<bool>> = const { OnceCell::new() };
}

fn fresh_id() -> u64 {
    NEXT_ID.with_borrow_mut(|next| {
        *next += 1;
        *next
    })
}

fn system_dark() -> Signal<bool> {
    SYSTEM_DARK.with(|cell| *cell.get_or_init(|| permanent_signal(false)))
}

/// Whether the app shows its dark colors right now. Reading it inside an
/// effect subscribes to the device's setting and the theme's mode.
fn dark() -> bool {
    match theme_mode() {
        Mode::System => system_dark().get(),
        Mode::Light => false,
        Mode::Dark => true,
    }
}

// ---------------------------------------------------------------------------
// Talking to the Kotlin side
// ---------------------------------------------------------------------------

fn env() -> JNIEnv<'static> {
    VM.get()
        .expect("the app's library is loaded by its activity")
        .get_env()
        .expect("Uxide's views are only used on Android's main thread")
}

/// Calls a static function of `dev.uxide.Bridge`.
fn call<'a>(env: &mut JNIEnv<'a>, name: &str, signature: &str, arguments: &[JValue]) -> jni::objects::JValueOwned<'a> {
    let class = BRIDGE.get().expect("the bridge class is found at load");
    let class: &JClass = class.as_obj().into();
    let result = env.call_static_method(class, name, signature, arguments);
    if env.exception_check().unwrap_or(false) {
        // The details go to the device log.
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        panic!("the Android side failed in `Bridge.{name}` (see the device log for the Java exception)");
    }
    result.unwrap_or_else(|error| panic!("could not call `Bridge.{name}`: {error}"))
}

/// A Java string for one call, or null.
fn string<'a>(env: &mut JNIEnv<'a>, value: Option<&str>) -> JObject<'a> {
    match value {
        Some(value) => env.new_string(value).map(JObject::from).unwrap_or_default(),
        None => JObject::null(),
    }
}

fn create(kind: &str, text: Option<&str>, number: f64) -> View {
    let mut env = env();
    let (kind, text) = (string(&mut env, Some(kind)), string(&mut env, text));
    let created = call(
        &mut env,
        "create",
        "(Ljava/lang/String;Ljava/lang/String;D)Landroid/view/View;",
        &[JValue::Object(&kind), JValue::Object(&text), JValue::Double(number)],
    )
    .l()
    .expect("`create` returns a view");
    let view = View(env.new_global_ref(&created).expect("a global reference"));
    for local in [kind, text, created] {
        let _ = env.delete_local_ref(local);
    }
    view
}

fn set(view: &View, property: &str, text: Option<&str>, number: f64) {
    let mut env = env();
    let (property, text) = (string(&mut env, Some(property)), string(&mut env, text));
    call(
        &mut env,
        "set",
        "(Landroid/view/View;Ljava/lang/String;Ljava/lang/String;D)V",
        &[JValue::Object(view.0.as_obj()), JValue::Object(&property), JValue::Object(&text), JValue::Double(number)],
    );
    for local in [property, text] {
        let _ = env.delete_local_ref(local);
    }
}

fn add(parent: &View, child: &View) {
    let mut env = env();
    call(
        &mut env,
        "add",
        "(Landroid/view/View;Landroid/view/View;)V",
        &[JValue::Object(parent.0.as_obj()), JValue::Object(child.0.as_obj())],
    );
}

fn clear(parent: &View) {
    let mut env = env();
    call(&mut env, "clear", "(Landroid/view/View;)V", &[JValue::Object(parent.0.as_obj())]);
}

fn listen(view: &View, event: &str, id: u64) {
    let mut env = env();
    let event = string(&mut env, Some(event));
    call(
        &mut env,
        "listen",
        "(Landroid/view/View;Ljava/lang/String;J)V",
        &[JValue::Object(view.0.as_obj()), JValue::Object(&event), JValue::Long(id as jlong)],
    );
    let _ = env.delete_local_ref(event);
}

fn act(name: &str, view: Option<&View>, text: Option<&str>, number: f64) {
    let mut env = env();
    let (name, text) = (string(&mut env, Some(name)), string(&mut env, text));
    let null = JObject::null();
    let target = view.map_or(&null, |view| view.0.as_obj());
    call(
        &mut env,
        "act",
        "(Ljava/lang/String;Landroid/view/View;Ljava/lang/String;D)V",
        &[JValue::Object(&name), JValue::Object(target), JValue::Object(&text), JValue::Double(number)],
    );
    for local in [name, text] {
        let _ = env.delete_local_ref(local);
    }
}

fn ask(name: &str, text: Option<&str>) -> Option<String> {
    let mut env = env();
    let (name, text) = (string(&mut env, Some(name)), string(&mut env, text));
    let answer = call(
        &mut env,
        "ask",
        "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        &[JValue::Object(&name), JValue::Object(&text)],
    )
    .l()
    .ok()?;
    if answer.is_null() {
        return None;
    }
    let answer = JString::from(answer);
    let value = env.get_string(&answer).ok().map(String::from);
    let _ = env.delete_local_ref(answer);
    value
}

/// Registers a handler for events from the Kotlin side and returns its id.
/// It is forgotten when the screen being built now goes away.
fn on_event(handler: impl Fn(Option<String>, f64) + 'static) -> u64 {
    let id = fresh_id();
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, Rc::new(handler)));
    on_cleanup(move || {
        HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
    });
    id
}

/// Registers a handler that runs at most once and then forgets itself.
fn once(handler: impl FnOnce() + 'static) -> u64 {
    let id = fresh_id();
    let handler = RefCell::new(Some(handler));
    let run: Handler = Rc::new(move |_, _| {
        if let Some(handler) = handler.borrow_mut().take() {
            handler();
        }
        HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
    });
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, run));
    id
}

// ---------------------------------------------------------------------------
// Entry points called from Kotlin
// ---------------------------------------------------------------------------

/// Connects the library to `dev.uxide.Bridge`. Called from the `JNI_OnLoad`
/// that `#[uxide::main]` generates; `app_main` is the app's `main`.
pub fn on_load(vm: *mut c_void, app_main: fn()) -> i32 {
    // SAFETY: Android passes a valid JavaVM pointer to JNI_OnLoad.
    let Ok(vm) = (unsafe { JavaVM::from_raw(vm.cast()) }) else {
        return jni::sys::JNI_ERR;
    };
    let registered = (|| -> jni::errors::Result<()> {
        let mut env = vm.get_env()?;
        let class = env.find_class("dev/uxide/Bridge")?;
        let native = |name: &str, signature: &str, function: *mut c_void| NativeMethod {
            name: name.into(),
            sig: signature.into(),
            fn_ptr: function,
        };
        env.register_native_methods(
            &class,
            &[
                native("nativeStart", "()V", native_start as *mut c_void),
                native("nativeEvent", "(JLjava/lang/String;D)V", native_event as *mut c_void),
                native("nativeHttp", "(JI[BLjava/lang/String;)V", native_http as *mut c_void),
                native("nativeRow", "(JJI)Landroid/view/View;", native_row as *mut c_void),
                native("nativeDark", "(Z)V", native_dark as *mut c_void),
                native("nativeSize", "(DD)V", native_size as *mut c_void),
                native("nativeLink", "(Ljava/lang/String;)V", native_link as *mut c_void),
                native("nativeActive", "(Z)V", native_active as *mut c_void),
            ],
        )?;
        let _ = BRIDGE.set(env.new_global_ref(class)?);
        Ok(())
    })();
    if registered.is_err() {
        return jni::sys::JNI_ERR;
    }
    let _ = VM.set(vm);
    let _ = APP_MAIN.set(app_main);
    jni::sys::JNI_VERSION_1_6
}

extern "system" fn native_start(_env: JNIEnv, _class: JClass) {
    set_platform(Rc::new(Android));
    guard(|| {
        if let Some(app_main) = APP_MAIN.get() {
            app_main();
        }
        if let Some(root) = crate::take_launched() {
            mount(root);
        }
    });
}

extern "system" fn native_event(mut env: JNIEnv, _class: JClass, id: jlong, text: JString, number: jdouble) {
    let text = (!text.is_null()).then(|| env.get_string(&text).map(String::from).unwrap_or_default());
    let handler = HANDLERS.with_borrow(|handlers| handlers.get(&(id as u64)).cloned());
    if let Some(handler) = handler {
        guard(|| handler(text, number));
    }
}

extern "system" fn native_http(
    mut env: JNIEnv,
    _class: JClass,
    id: jlong,
    status: jint,
    body: JByteArray,
    error: JString,
) {
    let Some(done) = REQUESTS.with_borrow_mut(|requests| requests.remove(&(id as u64))) else {
        return;
    };
    let result = if error.is_null() {
        Ok(Response {
            status: status as u16,
            body: if body.is_null() { Vec::new() } else { env.convert_byte_array(&body).unwrap_or_default() },
        })
    } else {
        Err(env.get_string(&error).map(String::from).unwrap_or_default())
    };
    guard(|| done(result));
}

extern "system" fn native_dark(_env: JNIEnv, _class: JClass, is_dark: jboolean) {
    guard(|| system_dark().set(is_dark != 0));
}

extern "system" fn native_link(mut env: JNIEnv, _class: JClass, link: JString) {
    let link = env.get_string(&link).map(String::from).unwrap_or_default();
    guard(|| {
        crate::router::open_link(&link);
    });
}

extern "system" fn native_active(_env: JNIEnv, _class: JClass, active: jboolean) {
    guard(|| set_app_active(active != 0));
}

extern "system" fn native_size(_env: JNIEnv, _class: JClass, width: jdouble, height: jdouble) {
    guard(|| set_window_size(width, height));
}

/// Gives the list a row for `position`: a new one when `row` is 0, otherwise
/// the reused row `row` is pointed at the new position and null is returned.
extern "system" fn native_row(env: JNIEnv, _class: JClass, list: jlong, row: jlong, position: jint) -> jobject {
    let (list, position) = (list as u64, position.max(0) as usize);
    if row != 0 {
        let index = LISTS.with_borrow(|lists| {
            lists.get(&list).and_then(|rows| rows.rows.get(&(row as u64)).map(|(index, _)| *index))
        });
        if let Some(index) = index {
            guard(|| index.set(position));
        }
        return std::ptr::null_mut();
    }

    let mut created = None;
    guard(|| {
        let build = LISTS.with_borrow(|lists| lists.get(&list).and_then(|rows| rows.build.clone()));
        let id = fresh_id();
        let ((index, holder), scope) = Scope::run(|| {
            let index = signal(position);
            let holder = create("column", None, 0.0);
            set(&holder, "padding", None, 14.0);
            if let Some(build) = build {
                add(&holder, &build_view(&build(index)));
            }
            set(&holder, "rowId", None, id as f64);
            (index, holder)
        });
        LISTS.with_borrow_mut(|lists| {
            if let Some(rows) = lists.get_mut(&list) {
                rows.rows.insert(id, (index, scope));
            }
        });
        created = Some(holder);
    });
    match created {
        // A new local reference for Java; the row's own reference stays with the views.
        Some(holder) => env.new_local_ref(holder.0.as_obj()).map(JObject::into_raw).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

// ---------------------------------------------------------------------------
// Colors
// ---------------------------------------------------------------------------

/// The colors of roles the theme does not set: (role, light, dark).
const DEFAULT_COLORS: [(Color, u32, u32); 10] = [
    (Color::Text, 0x000000, 0xFFFFFF),
    (Color::SecondaryText, 0x6B6B70, 0x98989F),
    (Color::Background, 0xFFFFFF, 0x000000),
    (Color::Surface, 0xF2F2F7, 0x1C1C1E),
    (Color::Accent, 0x007AFF, 0x0A84FF),
    (Color::OnAccent, 0xFFFFFF, 0xFFFFFF),
    (Color::Danger, 0xFF3B30, 0xFF453A),
    (Color::Success, 0x34C759, 0x30D158),
    (Color::Warning, 0xFF9500, 0xFF9F0A),
    (Color::Separator, 0xD1D1D6, 0x38383A),
];

/// A color as the opaque ARGB number Android uses. Reads the theme and the
/// appearance, so an effect that calls it follows both.
fn argb(color: Color) -> f64 {
    let is_dark = dark();
    let rgb = match (theme().colors_of(color), color) {
        (Some(((r, g, b), _)), _) if !is_dark => (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
        (Some((_, (r, g, b))), _) => (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
        (None, Color::Rgb(r, g, b)) => (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
        (None, role) => {
            // A custom color missing from the theme falls back to the text color.
            let role = if matches!(role, Color::Custom(_)) { Color::Text } else { role };
            DEFAULT_COLORS
                .iter()
                .find(|(known, ..)| *known == role)
                .map_or(0, |(_, light, in_dark)| if is_dark { *in_dark } else { *light })
        }
    };
    // Android colors are signed 32-bit numbers with the alpha on top.
    f64::from((0xFF00_0000_u32 | rgb) as i32)
}

/// Keeps a text view in the theme's font, or in `own` when the element names one.
fn bind_font(view: &View, own: Option<String>) {
    let view = view.clone();
    effect(move || {
        let theme = theme();
        if let Some(family) = own.as_deref().or(theme.font_family()) {
            set(&view, "font", Some(family), 0.0);
        }
    });
}

/// Keeps a color property in sync with its signals, the theme and the appearance.
fn bind_color(view: &View, property: &'static str, color: &Prop<Color>) {
    let (view, color) = (view.clone(), color.clone());
    effect(move || set(&view, property, None, argb(color.current())));
}

// ---------------------------------------------------------------------------
// Mounting
// ---------------------------------------------------------------------------

/// Runs the root component once and shows what it builds.
fn mount(root: impl FnOnce() -> Node) {
    // If a version of the app is already running (the activity was
    // recreated), its signals hand their values to the new one.
    let reloading = APP_SCOPE.with_borrow(Option::is_some);
    if reloading {
        hot::begin();
    }
    let ((), scope) = Scope::run(|| {
        // The parts the Kotlin side draws itself follow the theme too.
        effect(|| {
            let colors = [Color::Background, Color::Text, Color::SecondaryText, Color::Accent, Color::Separator]
                .map(|role| (argb(role) as i64).to_string())
                .join(",");
            act("palette", None, Some(&colors), if dark() { 1.0 } else { 0.0 });
        });
        show_root(&root());
    });
    APP_SCOPE.set(Some(scope));
    if reloading {
        hot::end();
    }
}

/// Shows the app's root element. An `if` or `match` there chooses between
/// whole layouts, such as one for phones and one for tablets.
fn show_root(node: &Node) {
    match node {
        Node::Fragment(children) if children.len() == 1 => show_root(&children[0]),
        Node::Dynamic(dynamic) => {
            let dynamic = dynamic.clone();
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                children_scope.replace(None);
                let ((), scope) = Scope::run(|| match nodes.as_slice() {
                    [single] => show_root(single),
                    many => {
                        let column = create("column", None, 0.0);
                        for node in many {
                            add(&column, &build_view(node));
                        }
                        act("root", Some(&column), None, 0.0);
                    }
                });
                children_scope.replace(Some((scope, state)));
            });
        }
        other => act("root", Some(&root_view(other)), None, 0.0),
    }
}

/// Turns the app's root element into the view that shows it.
fn root_view(node: &Node) -> View {
    match node {
        Node::Tabs(tabs) => {
            let bar = create("tabs", None, 0.0);
            for child in &tabs.children {
                let Node::Tab(tab) = child else {
                    continue;
                };
                let page = create("tab", Some(&tab.title), 0.0);
                if !tab.icon.is_empty() {
                    set(&page, "icon", Some(&outline(&tab.icon)), 2.0);
                }
                if let Some(badge) = &tab.badge {
                    let target = page.clone();
                    badge.bind(move |badge| set(&target, "badge", Some(&badge), 0.0));
                }
                for content in &tab.children {
                    let view = if matches!(content, Node::Stack(_)) { root_view(content) } else { build_view(content) };
                    add(&page, &view);
                }
                add(&bar, &page);
            }
            let target = bar.clone();
            effect(move || set(&target, "wide", None, if wide() { 1.0 } else { 0.0 }));
            if let Some(selected) = tabs.selected {
                let target = bar.clone();
                effect(move || set(&target, "selected", None, selected.get() as f64));
                listen(
                    &bar,
                    "tab",
                    on_event(move |_, position| {
                        let position = position.max(0.0) as usize;
                        if selected.get_untracked() != position {
                            selected.set(position);
                        }
                    }),
                );
            }
            bar
        }
        Node::Stack(stack) => {
            let native = create("stack", Some(&stack.title), if stack.hide_header { 0.0 } else { 1.0 });
            for child in &stack.children {
                add(&native, &build_view(child));
            }
            native
        }
        Node::Fragment(children) if children.len() == 1 => root_view(&children[0]),
        other => {
            let column = create("column", None, 0.0);
            add(&column, &build_view(other));
            column
        }
    }
}

/// Builds a screen that owns its signals and effects until Android reports
/// it removed. Returns the view and the id to hand to the Kotlin side.
fn owned_screen(build: BuildScreen) -> (View, u64) {
    let (view, scope) = Scope::run(|| {
        let column = create("column", None, 0.0);
        add(&column, &build_view(&build()));
        column
    });
    let id = fresh_id();
    SCREENS.with_borrow_mut(|screens| screens.insert(id, scope));
    let forget: Handler = Rc::new(move |_, _| {
        let scope = SCREENS.with_borrow_mut(|screens| screens.remove(&id));
        drop(scope);
        HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
    });
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, forget));
    (view, id)
}

// ---------------------------------------------------------------------------
// Platform services
// ---------------------------------------------------------------------------

struct Android;

impl Platform for Android {
    fn push(&self, title: String, build: BuildScreen) {
        let (view, id) = owned_screen(build);
        act("push", Some(&view), Some(&title), id as f64);
    }

    fn pop(&self) {
        act("pop", None, None, 0.0);
    }

    fn pop_to_root(&self) {
        act("popToRoot", None, None, 0.0);
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let (view, id) = owned_screen(build);
        act("replace", Some(&view), Some(&title), id as f64);
    }

    fn sheet(&self, build: BuildScreen) {
        let (view, id) = owned_screen(build);
        act("sheet", Some(&view), None, id as f64);
    }

    fn dismiss_sheet(&self) {
        act("dismiss", None, None, 0.0);
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        act("timeout", None, Some(&milliseconds.to_string()), once(done) as f64);
    }

    fn now(&self) -> f64 {
        ask("now", None).and_then(|now| now.parse().ok()).unwrap_or(0.0)
    }

    fn locale(&self) -> String {
        ask("locale", None).unwrap_or_else(|| "en".to_string())
    }

    fn share(&self, text: &str) {
        act("share", None, Some(text), 0.0);
    }

    fn http(&self, request: Request, done: HttpDone) {
        let id = fresh_id();
        REQUESTS.with_borrow_mut(|requests| requests.insert(id, done));
        let headers: String = request.headers.iter().map(|(name, value)| format!("{name}: {value}\n")).collect();
        let mut env = env();
        let (method, url, headers) = (
            string(&mut env, Some(&request.method)),
            string(&mut env, Some(&request.url)),
            string(&mut env, Some(&headers)),
        );
        let body = match &request.body {
            Some(body) => env.byte_array_from_slice(body).map(JObject::from).unwrap_or_default(),
            None => JObject::null(),
        };
        call(
            &mut env,
            "http",
            "(JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;[B)V",
            &[
                JValue::Long(id as jlong),
                JValue::Object(&method),
                JValue::Object(&url),
                JValue::Object(&headers),
                JValue::Object(&body),
            ],
        );
        for local in [method, url, headers, body] {
            let _ = env.delete_local_ref(local);
        }
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        ask("storage", Some(key))
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        match value {
            Some(value) => act("store", None, Some(&format!("{key}\n{value}")), 1.0),
            None => act("store", None, Some(key), 0.0),
        }
    }

    fn open_url(&self, url: &str) {
        act("open", None, Some(url), 0.0);
    }

    fn clipboard_set(&self, text: &str) {
        act("clipboard", None, Some(text), 0.0);
    }

    fn haptic(&self) {
        act("haptic", None, None, 0.0);
    }

    fn dialog(&self, title: &str, message: &str, confirmed: Option<Confirmed>) {
        let id = confirmed.map_or(0, once);
        act("alert", None, Some(&format!("{title}\n{message}")), id as f64);
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        let id = fresh_id();
        let (reply, events) = (call.reply, call.events);
        let handler: Handler = Rc::new(move |answer, _| {
            if !events {
                HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
            }
            reply(answer.as_deref().unwrap_or_default());
        });
        HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, handler));
        // The Kotlin side takes these three lines apart; JSON has no line breaks.
        let request = format!("{}\n{}\n{}", call.kotlin, call.function, call.arguments);
        act("module", None, Some(&request), id as f64);
        Box::new(move || {
            HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
            act("cancelModule", None, None, id as f64);
        })
    }

    fn show_error(&self, message: &str) {
        self.dialog("Something went wrong", message, None);
    }
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// Path data as the absolute moves, lines and curves the Kotlin side draws.
fn outline(path: &str) -> String {
    let mut data = String::new();
    for segment in parse_path(path) {
        match segment {
            Segment::MoveTo(x, y) => data.push_str(&format!("M {x} {y} ")),
            Segment::LineTo(x, y) => data.push_str(&format!("L {x} {y} ")),
            Segment::CurveTo(x1, y1, x2, y2, x, y) => data.push_str(&format!("C {x1} {y1} {x2} {y2} {x} {y} ")),
            Segment::Close => data.push_str("Z "),
        }
    }
    data
}

/// Applies what every visible element has: growing, fixed size, opacity.
fn apply_frame(view: &View, frame: &Frame) {
    if frame.grow > 0.0 {
        set(view, "grow", None, frame.grow);
    }
    if let Some(width) = frame.width {
        set(view, "width", None, width);
    }
    if let Some(height) = frame.height {
        set(view, "height", None, height);
    }
    if let Some(opacity) = &frame.opacity {
        let target = view.clone();
        opacity.bind(move |opacity| set(&target, "opacity", None, opacity));
    }
    for (name, value) in
        [("offsetX", &frame.offset_x), ("offsetY", &frame.offset_y), ("scale", &frame.scale), ("rotate", &frame.rotate)]
    {
        if let Some(value) = value {
            let target = view.clone();
            value.bind(move |value| set(&target, name, None, value));
        }
    }
    // After the first values, which are simply there.
    if let Some(time) = frame.animate {
        set(view, "animate", None, time);
    }
    if let Some(appear) = frame.appear {
        let motion = match appear {
            Appear::Fade => "fade",
            Appear::Rise => "rise",
            Appear::Grow => "grow",
        };
        set(view, "appear", Some(motion), 0.0);
    }
}

/// What a container element asks for, whichever kind it is.
struct Surface<'a> {
    kind: &'static str,
    children: &'a [Node],
    padding: f64,
    gap: f64,
    align: Align,
    justify: Justify,
    background: &'a Option<Prop<Color>>,
    corner_radius: f64,
    border: f64,
    border_color: &'a Option<Prop<Color>>,
    on_click: &'a Option<Rc<dyn Fn()>>,
}

/// Fills in a [`Surface`] from a `View`, `Row` or `ScrollView`.
macro_rules! container_of {
    ($kind:literal, $element:expr) => {
        container(Surface {
            kind: $kind,
            children: &$element.children,
            padding: $element.padding,
            gap: $element.gap,
            align: $element.align,
            justify: $element.justify,
            background: &$element.background,
            corner_radius: $element.corner_radius,
            border: $element.border,
            border_color: &$element.border_color,
            on_click: &$element.on_click,
        })
    };
}

fn container(settings: Surface) -> View {
    let native = create(settings.kind, None, 0.0);
    set(
        &native,
        "alignItems",
        None,
        match settings.align {
            Align::Stretch => 0.0,
            Align::Start => 1.0,
            Align::Center => 2.0,
            Align::End => 3.0,
        },
    );
    set(
        &native,
        "justify",
        None,
        match settings.justify {
            Justify::Start => 0.0,
            Justify::Center => 1.0,
            Justify::End => 2.0,
            Justify::SpaceBetween => 3.0,
        },
    );
    if settings.padding > 0.0 {
        set(&native, "padding", None, settings.padding);
    }
    if settings.gap > 0.0 {
        set(&native, "gap", None, settings.gap);
    }
    if let Some(background) = settings.background {
        bind_color(&native, "background", background);
    }
    if settings.corner_radius > 0.0 {
        set(&native, "corner", None, settings.corner_radius);
    }
    if settings.border > 0.0 {
        set(&native, "border", None, settings.border);
        bind_color(&native, "borderColor", &settings.border_color.clone().unwrap_or(Prop::Static(Color::Separator)));
    }
    if let Some(on_click) = settings.on_click.clone() {
        listen(&native, "click", on_event(move |_, _| on_click()));
    }
    for child in settings.children {
        add(&native, &build_view(child));
    }
    native
}

/// Creates the Android view for one element and, recursively, its children.
fn build_view(node: &Node) -> View {
    let view = build_element(node);
    if let Some(frame) = node.frame() {
        apply_frame(&view, frame);
    }
    view
}

fn build_element(node: &Node) -> View {
    match node {
        Node::View(view) => container_of!("column", view),
        Node::Row(row) => container_of!("row", row),
        Node::ScrollView(view) => container_of!("scroll", view),
        Node::Layers(layers) => container_of!("layers", layers),
        Node::Keyed(keyed) => {
            let region = create("region", None, 0.0);
            let (target, keyed) = (region.clone(), keyed.clone());
            let mut shown = KeyedRows::default();
            effect(move || {
                keyed.update(
                    &mut shown,
                    build_view,
                    |row| act("remove", Some(row), None, 0.0),
                    |row, position| {
                        // The next `add` to this region goes to this position.
                        act("position", Some(&target), None, position as f64);
                        add(&target, row);
                    },
                );
                act("relayout", Some(&target), None, 0.0);
            });
            region
        }
        Node::Fragment(children) => {
            let column = create("column", None, 0.0);
            for child in children {
                add(&column, &build_view(child));
            }
            column
        }
        Node::Dynamic(dynamic) => {
            // Continues its parent's direction and spacing (set by the Kotlin side).
            let region = create("region", None, 0.0);
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                children_scope.replace(None);
                clear(&target);
                let ((), scope) = Scope::run(|| {
                    for node in &nodes {
                        add(&target, &build_view(node));
                    }
                });
                children_scope.replace(Some((scope, state)));
                // The space the region takes may have changed.
                act("relayout", Some(&target), None, 0.0);
            });
            region
        }
        Node::Text(text) => {
            let native = create("text", None, 0.0);
            if let Some(size) = text.font_size {
                set(&native, "textSize", None, size);
            }
            set(&native, "weight", None, f64::from(text.weight.number()));
            bind_font(&native, text.font.clone());
            if let Some(line_height) = text.line_height {
                set(&native, "lineHeight", None, line_height);
            }
            match text.align {
                Align::Center => set(&native, "align", None, 1.0),
                Align::End => set(&native, "align", None, 2.0),
                Align::Start | Align::Stretch => {}
            }
            if text.max_lines > 0 {
                set(&native, "maxLines", None, f64::from(text.max_lines));
            }
            bind_color(&native, "color", &text.color.clone().unwrap_or(Prop::Static(Color::Text)));
            let target = native.clone();
            text.content.bind(move |content| set(&target, "text", Some(&content), 0.0));
            native
        }
        Node::Button(button) => {
            let native = create("button", None, 0.0);
            bind_font(&native, None);
            bind_color(&native, "color", &Prop::Static(Color::Accent));
            let target = native.clone();
            button.label.bind(move |label| set(&target, "text", Some(&label), 0.0));
            let target = native.clone();
            button.disabled.bind(move |disabled| set(&target, "enabled", None, if disabled { 0.0 } else { 1.0 }));
            if let Some(on_click) = button.on_click.clone() {
                listen(&native, "click", on_event(move |_, _| on_click()));
            }
            native
        }
        Node::TextInput(input) => {
            let native = create(if input.multiline { "textarea" } else { "input" }, None, 0.0);
            set(&native, "hint", Some(&input.placeholder), 0.0);
            bind_font(&native, None);
            set(&native, "inputType", None, f64::from(input_type(input)));
            let hint = input.content.map(|content| match content {
                ContentType::Name => "name",
                ContentType::Email => "emailAddress",
                ContentType::Password => "password",
                ContentType::NewPassword => "newPassword",
                ContentType::OneTimeCode => "smsOTPCode",
            });
            if let Some(hint) = hint {
                set(&native, "autofill", Some(hint), 0.0);
            }
            bind_color(&native, "color", &Prop::Static(Color::Text));
            bind_color(&native, "hintColor", &Prop::Static(Color::SecondaryText));
            if let Some(value) = input.value {
                // Signal -> field; the Kotlin side skips text it already shows.
                let target = native.clone();
                effect(move || set(&target, "text", Some(&value.get()), 0.0));
                // Field -> signal, on every keystroke.
                listen(
                    &native,
                    "text",
                    on_event(move |typed, _| {
                        let typed = typed.unwrap_or_default();
                        if value.get_untracked() != typed {
                            value.set(typed);
                        }
                    }),
                );
            }
            if let Some(on_submit) = input.on_submit.clone() {
                listen(&native, "submit", on_event(move |_, _| on_submit()));
            }
            if input.autofocus {
                act("focus", Some(&native), None, 0.0);
            }
            native
        }
        Node::Switch(switch) => {
            let native = create("switch", None, 0.0);
            bind_color(&native, "tint", &Prop::Static(Color::Accent));
            if let Some(value) = switch.value {
                let target = native.clone();
                effect(move || set(&target, "checked", None, if value.get() { 1.0 } else { 0.0 }));
                listen(
                    &native,
                    "change",
                    on_event(move |_, checked| {
                        if value.get_untracked() != (checked != 0.0) {
                            value.set(checked != 0.0);
                        }
                    }),
                );
            }
            native
        }
        Node::Spinner(_) => create("spinner", None, 0.0),
        Node::Icon(icon) => {
            let native = create("icon", None, 0.0);
            set(&native, "iconSize", None, icon.size);
            set(&native, "icon", Some(&outline(&icon.path)), icon.stroke);
            bind_color(&native, "color", &icon.color.clone().unwrap_or(Prop::Static(Color::Text)));
            native
        }
        Node::Image(image) => {
            let native = create("image", None, 0.0);
            bind_color(&native, "background", &Prop::Static(Color::Surface));
            if image.corner_radius > 0.0 {
                set(&native, "corner", None, image.corner_radius);
            }
            if !image.headers.is_empty() {
                let headers: String = image.headers.iter().map(|(name, value)| format!("{name}: {value}\n")).collect();
                set(&native, "headers", Some(&headers), 0.0);
            }
            if !image.alt.is_empty() {
                set(&native, "alt", Some(&image.alt), 0.0);
            }
            for (event, handler) in [("imageLoad", &image.on_load), ("imageError", &image.on_error)] {
                if let Some(handler) = handler.clone() {
                    listen(&native, event, on_event(move |_, _| handler()));
                }
            }
            if !image.source.is_empty() {
                set(&native, "src", Some(&image.source), 0.0);
            }
            native
        }
        Node::List(element) => list(element),
        Node::Native(native) => match (&native.android, &native.kotlin) {
            (Some(custom), _) => {
                let view = create("native", Some(&custom.class), 0.0);
                if let Some(setup) = &custom.setup {
                    setup(&view);
                }
                view
            }
            (None, Some(class)) => {
                let view = create("native", Some(class), 0.0);
                if let Some(value) = native.value {
                    let target = view.clone();
                    effect(move || set_value(&target, value.get()));
                    on_value(&view, move |picked| {
                        if value.get_untracked() != picked {
                            value.set(picked);
                        }
                    });
                }
                view
            }
            (None, None) => missing(&format!("`{}` has no Android implementation", native.name)),
        },
        Node::Tabs(_) => missing("`Tabs` must be the root element of the app"),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`"),
        Node::Stack(_) => {
            // A stack beside a sidebar, say: `push` goes to it.
            let native = root_view(node);
            act("activeStack", Some(&native), None, 0.0);
            native
        }
    }
}

/// Android's input type number for a text field.
fn input_type(input: &crate::TextInput) -> i32 {
    const TEXT: i32 = 0x1;
    const NUMBER: i32 = 0x2;
    const PHONE: i32 = 0x3;
    const URI: i32 = 0x10;
    const EMAIL: i32 = 0x20;
    const PASSWORD: i32 = 0x80;
    const DECIMAL: i32 = 0x2000;
    const CAP_SENTENCES: i32 = 0x4000;
    const MULTI_LINE: i32 = 0x20000;
    const NO_SUGGESTIONS: i32 = 0x80000;

    if input.secure {
        return TEXT | PASSWORD;
    }
    let mut kind = match input.keyboard {
        Keyboard::Text => TEXT,
        Keyboard::Number => NUMBER,
        Keyboard::Decimal => NUMBER | DECIMAL,
        Keyboard::Email => TEXT | EMAIL,
        Keyboard::Phone => PHONE,
        Keyboard::Url => TEXT | URI,
    };
    if input.keyboard == Keyboard::Text {
        // Codes and names are typed as they are; ordinary text gets help.
        let literal = input.plain || matches!(input.content, Some(ContentType::OneTimeCode));
        kind |= if literal { NO_SUGGESTIONS } else { CAP_SENTENCES };
    }
    if input.multiline {
        kind |= MULTI_LINE;
    }
    kind
}

fn list(list: &List) -> View {
    let native = create("list", None, 0.0);
    let id = fresh_id();
    LISTS.with_borrow_mut(|lists| {
        lists.insert(id, Rows { build: list.row.clone(), rows: HashMap::new() });
    });
    // The rows' signals and effects go when the list's screen does.
    on_cleanup(move || {
        let rows = LISTS.with_borrow_mut(|lists| lists.remove(&id));
        drop(rows);
    });
    listen(&native, "rows", id);
    match list.on_select.clone() {
        Some(on_select) => {
            listen(&native, "select", on_event(move |_, position| on_select(position.max(0.0) as usize)))
        }
        None => set(&native, "selectable", None, 0.0),
    }
    let target = native.clone();
    list.count.bind(move |count| set(&target, "count", None, count as f64));
    native
}

/// A visible note in place of an element that cannot be shown here.
fn missing(message: &str) -> View {
    let note = create("text", None, 0.0);
    set(&note, "text", Some(message), 0.0);
    bind_color(&note, "color", &Prop::Static(Color::Danger));
    note
}
