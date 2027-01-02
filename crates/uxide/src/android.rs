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

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use jni::errors::LogErrorAndDefault;
use jni::objects::{JByteArray, JClass, JObject, JString, JValue, JValueOwned};
use jni::refs::Global;
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::sys::{jboolean, jdouble, jint, jlong};
use jni::{Env, EnvUnowned, JavaVM, NativeMethod, jni_sig, jni_str};

use crate::canvas::{Mark, Point, Shape, Size};
use crate::gradient::{Fill, Gradient};
use crate::handles::ScrollTo;
use crate::header::Header;
use crate::icon::{Segment, parse_path};
use crate::language::{self, right_to_left, words};
use crate::late;

/// What an element becomes, and the app's root.
pub(crate) type Built = View;
pub(crate) type BuiltRoot = View;

use crate::module::{Cancel, NativeCall};
use crate::platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, Response, finish_reload, guard, set_platform,
};
use crate::reactive::{Scope, Signal, effect, hot, on_cleanup, permanent_signal, signal};
use crate::theme::{Mode, theme, theme_mode};
use crate::view::{
    Align, Appear, Color, ContentType, Drag, Edges, Frame, Justify, Keyboard, KeyedRows, List, Native, Node, Pinch,
    Prop, Refresh, ReturnKey, Scrolling, Separators,
};
use crate::window::{
    AppState, set_app_state, set_keyboard_visible, set_reduced_motion, set_text_scale, set_window_size, text_scale,
    wide,
};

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
pub struct View(Arc<Global<JObject<'static>>>);

/// Calls `setValue(double)` on a custom element.
pub fn set_value(view: &View, value: f64) {
    set(view, "value", None, value);
}

/// Runs `handler` when a custom element reports a number with
/// `Bridge.emit(view, value)`.
pub fn on_value(view: &View, handler: impl Fn(f64) + 'static) {
    listen(view, "value", on_event(move |_, value| handler(value)));
}

static BRIDGE: OnceLock<Global<JClass<'static>>> = OnceLock::new();
/// The app's `main`; that of the newest code after a hot reload.
static APP_MAIN: Mutex<Option<fn()>> = Mutex::new(None);

type Handler = Rc<dyn Fn(Option<String>, f64)>;

struct Rows {
    build: Option<Rc<dyn Fn(Signal<usize>) -> Node>>,
    /// The space above and below the content of a row, and at its sides.
    space: (f64, f64),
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

/// What a function of `dev.uxide.Bridge` is called with.
enum Argument<'a> {
    Text(Option<&'a str>),
    View(Option<&'a View>),
    Bytes(Option<&'a [u8]>),
    Number(f64),
    Id(u64),
}

/// Calls a static function of `dev.uxide.Bridge` and turns what it returns
/// into a Rust value with `read`.
fn call<T>(
    name: &'static JNIStr,
    signature: MethodSignature,
    arguments: &[Argument],
    read: impl FnOnce(&mut Env, JValueOwned) -> jni::errors::Result<T>,
) -> T {
    let class = BRIDGE.get().expect("the bridge class is found at load");
    let vm = JavaVM::singleton().expect("the app's library is loaded by its activity");
    // The Java references made in here are freed at its end.
    let result = vm.attach_current_thread(|env| {
        let objects = arguments
            .iter()
            .map(|argument| match argument {
                Argument::Text(Some(text)) => env.new_string(text).map(JObject::from),
                Argument::Bytes(Some(bytes)) => env.byte_array_from_slice(bytes).map(JObject::from),
                _ => Ok(JObject::null()),
            })
            .collect::<jni::errors::Result<Vec<_>>>()?;
        let values: Vec<_> = arguments
            .iter()
            .zip(&objects)
            .map(|(argument, object)| match argument {
                Argument::View(Some(view)) => JValue::Object(view.0.as_obj()),
                Argument::Text(_) | Argument::Bytes(_) | Argument::View(None) => JValue::Object(object),
                Argument::Number(number) => JValue::Double(*number),
                Argument::Id(id) => JValue::Long(*id as jlong),
            })
            .collect();
        let returned = env.call_static_method(class, name, signature, &values);
        if env.exception_check() {
            // The details go to the device log.
            env.exception_describe();
            env.exception_clear();
        }
        read(env, returned?)
    });
    match result {
        Ok(value) => value,
        Err(jni::errors::Error::JavaException) => {
            panic!("the Android side failed in `Bridge.{name}` (see the device log for the Java exception)")
        }
        Err(error) => panic!("could not call `Bridge.{name}`: {error}"),
    }
}

/// What a library in Rust needs that calls Java on its own, such as WebRTC: the `JavaVM` and the
/// `Context` of the app, a global reference. Both stay valid as long as the app runs.
pub fn java() -> (*mut c_void, *mut c_void) {
    static CONTEXT: std::sync::OnceLock<Global<JObject<'static>>> = std::sync::OnceLock::new();
    let context = CONTEXT.get_or_init(|| {
        call(jni_str!("appContext"), jni_sig!("()Landroid/content/Context;"), &[], |env, context| {
            env.new_global_ref(context.l()?)
        })
    });
    let vm = JavaVM::singleton().expect("the app's library is loaded by its activity");
    (vm.get_raw().cast(), context.as_raw().cast())
}

/// For the functions that return nothing.
fn nothing(_: &mut Env, _: JValueOwned) -> jni::errors::Result<()> {
    Ok(())
}

fn create(kind: &str, text: Option<&str>, number: f64) -> View {
    call(
        jni_str!("create"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;D)Landroid/view/View;"),
        &[Argument::Text(Some(kind)), Argument::Text(text), Argument::Number(number)],
        |env, view| Ok(View(Arc::new(env.new_global_ref(view.l()?)?))),
    )
}

fn set(view: &View, property: &str, text: Option<&str>, number: f64) {
    call(
        jni_str!("set"),
        jni_sig!("(Landroid/view/View;Ljava/lang/String;Ljava/lang/String;D)V"),
        &[Argument::View(Some(view)), Argument::Text(Some(property)), Argument::Text(text), Argument::Number(number)],
        nothing,
    );
}

fn add(parent: &View, child: &View) {
    call(
        jni_str!("add"),
        jni_sig!("(Landroid/view/View;Landroid/view/View;)V"),
        &[Argument::View(Some(parent)), Argument::View(Some(child))],
        nothing,
    );
}

fn clear(parent: &View) {
    call(jni_str!("clear"), jni_sig!("(Landroid/view/View;)V"), &[Argument::View(Some(parent))], nothing);
}

fn listen(view: &View, event: &str, id: u64) {
    call(
        jni_str!("listen"),
        jni_sig!("(Landroid/view/View;Ljava/lang/String;J)V"),
        &[Argument::View(Some(view)), Argument::Text(Some(event)), Argument::Id(id)],
        nothing,
    );
}

fn act(name: &str, view: Option<&View>, text: Option<&str>, number: f64) {
    call(
        jni_str!("act"),
        jni_sig!("(Ljava/lang/String;Landroid/view/View;Ljava/lang/String;D)V"),
        &[Argument::Text(Some(name)), Argument::View(view), Argument::Text(text), Argument::Number(number)],
        nothing,
    );
}

fn ask(name: &str, text: Option<&str>) -> Option<String> {
    call(
        jni_str!("ask"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
        &[Argument::Text(Some(name)), Argument::Text(text)],
        |env, answer| {
            let answer = env.cast_local::<JString>(answer.l()?)?;
            if answer.is_null() { Ok(None) } else { answer.try_to_string(env).map(Some) }
        },
    )
}

/// On any thread.
pub(crate) fn folder(kind: Folder) -> Option<PathBuf> {
    ask(if kind == Folder::Data { "dataFolder" } else { "cacheFolder" }, None).map(PathBuf::from)
}

/// The width of a text, how far it goes above its line, and the height of a line.
pub(crate) fn measure_text(text: &str, size: f64, weight: crate::Weight, font: Option<&str>) -> (f64, f64, f64) {
    let label = uxv::json!({ "text": text, "size": size, "weight": weight.number(), "font": font });
    let answer = ask("textSize", Some(&label.to_string())).unwrap_or_default();
    let mut numbers = answer.split(' ').map(|number| number.parse().unwrap_or(0.0));
    let mut next = || numbers.next().unwrap_or(0.0);
    (next(), next(), next())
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
    let vm = unsafe { JavaVM::from_raw(vm.cast()) };
    let registered = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let class = env.find_class(jni_str!("dev/uxide/Bridge"))?;
        // SAFETY: the functions are the ones below, and take and return what
        // the signatures say, after the environment and the class.
        let native = |name, signature, function| unsafe { NativeMethod::from_raw_parts(name, signature, function) };
        let functions = [
            native(jni_str!("nativeStart"), jni_str!("()V"), native_start as *mut c_void),
            native(jni_str!("nativeEvent"), jni_str!("(JLjava/lang/String;D)V"), native_event as *mut c_void),
            native(
                jni_str!("nativeHttp"),
                jni_str!("(JILjava/lang/String;[BLjava/lang/String;)V"),
                native_http as *mut c_void,
            ),
            native(
                jni_str!("nativeFrameNewer"),
                jni_str!("(II[I)Z"),
                crate::video::android::newer_frame as *mut c_void,
            ),
            native(
                jni_str!("nativeFrameWrite"),
                jni_str!("(IIILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z"),
                crate::video::android::write_frame as *mut c_void,
            ),
            native(
                jni_str!("nativeFrameTaken"),
                jni_str!("(IIIJLjava/nio/ByteBuffer;ILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;II)V"),
                crate::video::android::frame_taken as *mut c_void,
            ),
            native(
                jni_str!("nativeScreenTaken"),
                jni_str!("(IIJLjava/nio/ByteBuffer;I)V"),
                crate::video::android::screen_taken as *mut c_void,
            ),
            native(jni_str!("nativeRow"), jni_str!("(JJI)Landroid/view/View;"), native_row as *mut c_void),
            native(jni_str!("nativeDark"), jni_str!("(Z)V"), native_dark as *mut c_void),
            native(jni_str!("nativeSize"), jni_str!("(DD)V"), native_size as *mut c_void),
            native(jni_str!("nativeTextScale"), jni_str!("(D)V"), native_text_scale as *mut c_void),
            native(jni_str!("nativeLessMotion"), jni_str!("(Z)V"), native_less_motion as *mut c_void),
            native(jni_str!("nativeLink"), jni_str!("(Ljava/lang/String;)V"), native_link as *mut c_void),
            native(jni_str!("nativeActive"), jni_str!("(I)V"), native_active as *mut c_void),
            native(jni_str!("nativeKeyboard"), jni_str!("(Z)V"), native_keyboard as *mut c_void),
            native(jni_str!("nativeWake"), jni_str!("()V"), native_wake as *mut c_void),
            native(jni_str!("nativeBegin"), jni_str!("()V"), native_begin as *mut c_void),
            native(jni_str!("nativeWoken"), jni_str!("(JLjava/lang/String;)V"), native_woken as *mut c_void),
        ];
        // SAFETY: in Kotlin all of them are static functions of the class.
        unsafe { env.register_native_methods(&class, &functions)? };
        let _ = BRIDGE.set(env.new_global_ref(class)?);
        Ok(())
    });
    if registered.is_err() {
        return jni::sys::JNI_ERR;
    }
    *APP_MAIN.lock().unwrap_or_else(PoisonError::into_inner) = Some(app_main);
    crate::tasks::set_call_home(|| call(jni_str!("wake"), jni_sig!("()V"), &[], nothing));
    jni::sys::JNI_VERSION_1_6
}

/// Reads a string that Kotlin passed; `None` for null.
fn read_text(env: &mut EnvUnowned, text: &JString) -> Option<String> {
    if text.is_null() {
        return None;
    }
    env.with_env(|env| text.try_to_string(env).map(Some)).resolve::<LogErrorAndDefault>().or(Some(String::new()))
}

thread_local! {
    /// Whether `main` has run without a screen. What it has set up stays, also a runtime with work in it.
    static BEGUN: Cell<bool> = const { Cell::new(false) };
}

fn run_main() {
    let app_main = *APP_MAIN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(app_main) = app_main {
        app_main();
    }
}

/// A message of a server has started the app, and nobody looks at it.
extern "system" fn native_begin(_env: EnvUnowned, _class: JClass) {
    set_platform(Rc::new(Android));
    BEGUN.set(true);
    guard(|| {
        set_app_state(AppState::Background);
        run_main();
    });
}

extern "system" fn native_woken(mut env: EnvUnowned, _class: JClass, id: jlong, message: JString) {
    let message = read_text(&mut env, &message).unwrap_or_default();
    guard(|| {
        crate::wake::woken(&message, move |answer| act("woken", None, Some(&answer), id as f64));
    });
}

extern "system" fn native_start(_env: EnvUnowned, _class: JClass) {
    set_platform(Rc::new(Android));
    guard(|| {
        if !BEGUN.take() {
            run_main();
        }
        if let Some(root) = crate::take_launched() {
            mount(root);
        }
    });
}

extern "system" fn native_event(mut env: EnvUnowned, _class: JClass, id: jlong, text: JString, number: jdouble) {
    let text = read_text(&mut env, &text);
    let handler = HANDLERS.with_borrow(|handlers| handlers.get(&(id as u64)).cloned());
    if let Some(handler) = handler {
        guard(|| handler(text, number));
    }
}

extern "system" fn native_http(
    mut env: EnvUnowned,
    _class: JClass,
    id: jlong,
    status: jint,
    headers: JString,
    body: JByteArray,
    error: JString,
) {
    let Some(done) = REQUESTS.with_borrow_mut(|requests| requests.remove(&(id as u64))) else {
        return;
    };
    let result = match read_text(&mut env, &error) {
        Some(error) => Err(error),
        None => {
            let headers = read_text(&mut env, &headers).unwrap_or_default();
            let headers = headers.lines().filter_map(|line| line.split_once(": "));
            let body = match body.is_null() {
                true => Vec::new(),
                false => env.with_env(|env| env.convert_byte_array(&body)).resolve::<LogErrorAndDefault>(),
            };
            Ok(Response {
                status: status as u16,
                body,
                headers: headers.map(|(name, value)| (name.to_string(), value.to_string())).collect(),
            })
        }
    };
    guard(|| done(result));
}

extern "system" fn native_dark(_env: EnvUnowned, _class: JClass, is_dark: jboolean) {
    guard(|| system_dark().set(is_dark));
}

extern "system" fn native_link(mut env: EnvUnowned, _class: JClass, link: JString) {
    let link = read_text(&mut env, &link).unwrap_or_default();
    guard(|| {
        crate::router::open_link(&link);
    });
}

extern "system" fn native_active(_env: EnvUnowned, _class: JClass, state: jint) {
    let state = match state {
        0 => AppState::Background,
        1 => AppState::Covered,
        _ => AppState::Active,
    };
    guard(|| set_app_state(state));
}

extern "system" fn native_keyboard(_env: EnvUnowned, _class: JClass, visible: jboolean) {
    guard(|| set_keyboard_visible(visible));
}

/// Async code that another thread woke goes on.
extern "system" fn native_wake(_env: EnvUnowned, _class: JClass) {
    crate::tasks::run_ready();
}

extern "system" fn native_text_scale(_env: EnvUnowned, _class: JClass, scale: jdouble) {
    guard(|| set_text_scale(scale));
}

extern "system" fn native_less_motion(_env: EnvUnowned, _class: JClass, less: jboolean) {
    guard(|| set_reduced_motion(less));
}

extern "system" fn native_size(_env: EnvUnowned, _class: JClass, width: jdouble, height: jdouble) {
    guard(|| set_window_size(width, height));
}

/// Gives the list a row for `position`: a new one when `row` is 0, otherwise
/// the reused row `row` is pointed at the new position and null is returned.
extern "system" fn native_row<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    list: jlong,
    row: jlong,
    position: jint,
) -> JObject<'local> {
    let (list, position) = (list as u64, position.max(0) as usize);
    if row != 0 {
        let index = LISTS.with_borrow(|lists| {
            lists.get(&list).and_then(|rows| rows.rows.get(&(row as u64)).map(|(index, _)| *index))
        });
        if let Some(index) = index {
            guard(|| index.set(position));
        }
        return JObject::null();
    }

    let mut created = None;
    guard(|| {
        let (build, (above, beside)) = LISTS
            .with_borrow(|lists| lists.get(&list).map(|rows| (rows.build.clone(), rows.space)))
            .unwrap_or_default();
        let id = fresh_id();
        let ((index, holder), scope) = Scope::run(|| {
            let index = signal(position);
            let holder = create("column", None, 0.0);
            set(&holder, "sides", Some(&format!("{beside},{above},{beside},{above}")), 0.0);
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
        Some(holder) => env.with_env(|env| env.new_local_ref(holder.0.as_obj())).resolve::<LogErrorAndDefault>(),
        None => JObject::null(),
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
pub(crate) fn argb(color: Color) -> f64 {
    let (color, alpha) = color.parts();
    faded(color, alpha)
}

/// Some of a color that is not see-through itself.
fn faded(color: Color, mut alpha: f64) -> f64 {
    let is_dark = dark();
    let theme = theme();
    let (in_light, in_dark) = theme.alphas_of(color);
    alpha *= if is_dark { in_dark } else { in_light };
    let rgb = match (theme.colors_of(color), color) {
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
    f64::from((((alpha * 255.0).round() as u32) << 24 | rgb) as i32)
}

/// A gradient as `Shades` in Kotlin reads it: from where to where it goes,
/// then its places and colors.
fn shades(gradient: &Gradient, opacity: f64) -> String {
    let ends = gradient.ends().map_or(String::new(), |(from, to)| format!("{},{},{},{}", from.0, from.1, to.0, to.1));
    let stop = |(at, color, alpha): (f64, Color, f64)| format!("|{at}:{}", faded(color, alpha * opacity));
    ends + &gradient.stops().into_iter().map(stop).collect::<String>()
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

/// Keeps a text as large as the user wants it. Android itself measures a text
/// only once with the size set in the system.
fn bind_text_size(view: &View, size: Option<f64>, line_height: Option<f64>, max_scale: Option<f64>) {
    /// What `create` sets.
    const USUAL: f64 = 17.0;
    let view = view.clone();
    let max = max_scale.map(|max| max.to_string());
    let shown = Cell::new((USUAL, 0.0));
    effect(move || {
        let scale = text_scale();
        let size = size.unwrap_or(USUAL);
        if shown.get() != (size, scale) && (shown.get().1 != 0.0 || size != USUAL || max.is_some()) {
            set(&view, "textSize", max.as_deref(), size);
        }
        shown.set((size, scale));
        if let Some(line_height) = line_height {
            set(&view, "lineHeight", max.as_deref(), line_height);
        }
    });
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
    let old_screens = SCREENS.take();
    if language::is_known() {
        // The app may have other languages than the system.
        act("direction", None, None, if right_to_left() { 1.0 } else { 0.0 });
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
        // The screens of the old code, which are gone with their views.
        drop(old_screens);
        finish_reload();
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

/// Shows a screen's title and buttons in the bar of its stack.
fn follow_header(screen: &View, header: Header) {
    let titled = screen.clone();
    effect(move || act("title", Some(&titled), Some(&header.title()), 0.0));
    let screen = screen.clone();
    effect(move || {
        let actions: Vec<_> = header
            .actions()
            .into_iter()
            .map(|action| {
                let run = action.on_click;
                uxv::json!({
                    "label": action.label,
                    "icon": action.icon.map(outline),
                    "leading": action.leading,
                    "color": action.destructive.then(|| argb(Prop::Static(Color::Danger).current())),
                    "id": on_event(move |_, _| run()),
                })
            })
            .collect();
        act("actions", Some(&screen), Some(&uxv::Json::List(actions).to_string()), 0.0);
    });
}

/// Builds the rows of a `for` with a key.
pub(crate) fn build_keyed(keyed: &crate::view::Keyed) -> View {
    let region = create("region", None, 0.0);
    let (target, keyed) = (region.clone(), keyed.clone());
    let mut shown = KeyedRows::default();
    effect(move || {
        act("places", Some(&target), None, 0.0);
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

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> View {
    let native = create("button", None, 0.0);
    bind_text_size(&native, None, None, None);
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

/// Builds a `Switch`.
pub(crate) fn build_switch(switch: &crate::Switch) -> View {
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

/// Builds a `Spinner`.
pub(crate) fn build_spinner(_: &crate::Spinner) -> View {
    create("spinner", None, 0.0)
}

/// Builds an `Icon`.
pub(crate) fn build_icon(icon: &crate::Icon) -> View {
    let native = create("icon", None, 0.0);
    set(&native, "iconSize", None, icon.size);
    set(&native, "icon", Some(&outline(&icon.path)), icon.stroke);
    bind_color(&native, "color", &icon.color.clone().unwrap_or(Prop::Static(Color::Text)));
    native
}

/// Builds a `Canvas`.
pub(crate) fn build_canvas(canvas: &crate::Canvas) -> View {
    let native = create("canvas", None, 0.0);
    let size = signal(Size::default());
    listen(
        &native,
        "size",
        on_event(move |place, _| {
            let Point { x, y } = place.as_deref().and_then(point).unwrap_or_default();
            size.set(Size { width: x, height: y });
        }),
    );
    if let Some(on_hold) = canvas.on_hold.clone() {
        listen(&native, "hold", on_event(move |place, _| on_hold(place.as_deref().and_then(point))));
    }
    let target = native.clone();
    canvas.bind(size, move |shapes| set(&target, "shapes", Some(&drawing(&shapes)), 0.0));
    native
}

/// Builds an `Image`.
pub(crate) fn build_image(image: &crate::Image) -> View {
    let native = create("image", None, 0.0);
    bind_color(&native, "background", &Prop::Static(image.placeholder.unwrap_or(Color::Surface)));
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
    let target = native.clone();
    // The size must be known by then, so it is set here already.
    for (name, size) in [("width", &image.frame.width), ("height", &image.frame.height)] {
        if let Some(size) = size {
            set(&native, name, None, size.current());
        }
    }
    image.source.bind(move |source| set(&target, "src", Some(&source), 0.0));
    native
}

/// Builds a `Native` element.
pub(crate) fn build_native(native: &crate::Native) -> View {
    match (&native.android, &native.kotlin) {
        (Some(custom), _) => {
            let view = create("native", Some(&custom.class), 0.0);
            if let Some(setup) = &custom.setup {
                setup(&view);
            }
            view
        }
        (None, Some(class)) => {
            let view = create("native", Some(class), 0.0);
            if let Some(data) = &native.data {
                let target = view.clone();
                data.bind(move |data| set(&target, "data", Some(&data), 0.0));
            }
            if let Some(report) = native.on_event.clone() {
                listen(&view, "event", on_event(move |event, _| report(event.as_deref().unwrap_or("null"))));
            }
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
    }
}

/// Builds a `TextInput`.
pub(crate) fn build_text_input(input: &crate::TextInput) -> View {
    let native = create(if input.multiline { "textarea" } else { "input" }, None, 0.0);
    set(&native, "hint", Some(&input.placeholder), 0.0);
    if input.weight != crate::Weight::Regular {
        set(&native, "weight", None, f64::from(input.weight.number()));
    }
    bind_font(&native, input.font.clone());
    bind_text_size(&native, input.font_size, None, None);
    if input.bare {
        set(&native, "bare", None, 1.0);
    }
    if input.multiline && input.max_lines > 0 {
        set(&native, "mostLines", None, f64::from(input.max_lines));
    }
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
    bind_color(&native, "lineColor", &Prop::Static(Color::SecondaryText));
    bind_color(&native, "focusColor", &Prop::Static(Color::Accent));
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
    if let Some(key) = input.return_key {
        let key = match key {
            ReturnKey::Done => "done",
            ReturnKey::Go => "go",
            ReturnKey::Next => "next",
            ReturnKey::Search => "search",
            ReturnKey::Send => "send",
        };
        set(&native, "returnKey", Some(key), 0.0);
    }
    let changed = input.focus_changed();
    listen(&native, "focus", on_event(move |_, has_it| changed(has_it != 0.0)));
    if let Some(focus) = input.focus {
        let target = native.clone();
        focus.bind(move |take| act(if take { "focus" } else { "blur" }, Some(&target), None, 0.0));
    }
    if input.autofocus {
        // Once the screen has come in.
        act("focus", Some(&native), None, 250.0);
    }
    native
}

/// Builds the `Tabs` of the app.
pub(crate) fn build_tabs(tabs: &crate::Tabs) -> View {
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

/// Builds a `Stack`.
pub(crate) fn build_stack(stack: &crate::Stack) -> View {
    let native = create("stack", None, if stack.hide_header { 0.0 } else { 1.0 });
    follow_header(&native, stack.header);
    for child in &stack.children {
        add(&native, &build_view(child));
    }
    native
}

/// Turns the app's root element into the view that shows it.
fn root_view(node: &Node) -> View {
    match node {
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(stack) => late::stack(stack),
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
fn owned_screen(title: Option<String>, build: BuildScreen) -> (View, u64) {
    let (view, scope) = Scope::run(|| {
        let column = create("column", None, 0.0);
        let node = match title {
            Some(title) => {
                let (header, node) = Header::build(title, build);
                follow_header(&column, header);
                node
            }
            None => build(),
        };
        add(&column, &build_view(&node));
        column
    });
    let id = fresh_id();
    SCREENS.with_borrow_mut(|screens| screens.insert(id, scope));
    let forget: Handler = Rc::new(move |event, sheet| {
        if event.as_deref() == Some("cancelled") {
            crate::sheets::close_by_user(sheet as u64);
            return;
        }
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
        let (view, id) = owned_screen(Some(title), build);
        act("push", Some(&view), Some(&words().back), id as f64);
    }

    fn pop(&self) {
        act("pop", None, None, 0.0);
    }

    fn pop_to_root(&self) {
        act("popToRoot", None, None, 0.0);
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let (view, id) = owned_screen(Some(title), build);
        act("replace", Some(&view), None, id as f64);
    }

    fn cover(&self, id: u64, build: BuildScreen) {
        let (view, screen) = owned_screen(None, build);
        act("cover", Some(&view), Some(&id.to_string()), screen as f64);
    }

    fn uncover(&self, id: u64) {
        act("uncover", None, None, id as f64);
    }

    fn sheet(&self, id: u64, over_cover: bool, build: BuildScreen) {
        let (view, screen) = owned_screen(None, build);
        act(if over_cover { "coverSheet" } else { "sheet" }, Some(&view), Some(&id.to_string()), screen as f64);
    }

    fn dismiss_sheet(&self, id: u64) {
        act("dismiss", None, None, id as f64);
    }

    fn hold_sheet(&self, id: u64, held: bool) {
        act("holdSheet", None, Some(if held { "yes" } else { "no" }), id as f64);
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        act("timeout", None, Some(&milliseconds.to_string()), once(done) as f64);
    }

    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        let id = fresh_id();
        let done = Cell::new(Some(done));
        let run: Handler = Rc::new(move |_, time| {
            HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
            if let Some(done) = done.take() {
                done(time);
            }
        });
        HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, run));
        act("frame", None, None, id as f64);
    }

    fn now(&self) -> f64 {
        ask("now", None).and_then(|now| now.parse().ok()).unwrap_or(0.0)
    }

    fn local_time(&self, at: Option<f64>) -> String {
        ask("localTime", at.map(|at| at.to_string()).as_deref()).unwrap_or_default()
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
        call(
            jni_str!("http"),
            jni_sig!("(JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;[B)V"),
            &[
                Argument::Id(id),
                Argument::Text(Some(&request.method)),
                Argument::Text(Some(&request.url)),
                Argument::Text(Some(&headers)),
                Argument::Bytes(request.body.as_deref()),
            ],
            nothing,
        );
    }

    fn asset(&self, path: &str) -> String {
        // Web views know this address too.
        format!("file:///android_asset/app/{path}")
    }

    fn folder(&self, kind: Folder) -> Option<PathBuf> {
        folder(kind)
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

    fn open_app_settings(&self) {
        act("appSettings", None, None, 0.0);
    }

    fn open_url(&self, url: &str) {
        act("open", None, Some(url), 0.0);
    }

    fn clipboard_set(&self, text: &str) {
        act("clipboard", None, Some(text), 0.0);
    }

    fn hide_keyboard(&self) {
        act("blur", None, None, 0.0);
    }

    fn forget_pictures(&self) {
        act("forgetPictures", None, None, 0.0);
    }

    fn haptic(&self) {
        act("haptic", None, None, 0.0);
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        let id = confirmed.map_or(0, |confirmed| {
            let id = fresh_id();
            let confirmed = Cell::new(Some(confirmed));
            // The number tells that it was closed without the action.
            let closed: Handler = Rc::new(move |_, dismissed| {
                let _forgotten = HANDLERS.with_borrow_mut(|handlers| handlers.remove(&id));
                if let Some(confirmed) = confirmed.take().filter(|_| dismissed == 0.0) {
                    confirmed();
                }
            });
            HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, closed));
            id
        });
        let Dialog { title, message, action, cancel, destructive } = dialog;
        let words = words();
        let details = uxv::json!({
            "title": title, "message": message, "action": action.as_ref().unwrap_or(&words.ok), "cancel": cancel.as_ref().unwrap_or(&words.cancel), "destructive": destructive,
        });
        act("alert", None, Some(&details.to_string()), id as f64);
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
        self.dialog(&Dialog::new("Something went wrong").message(message), None);
    }
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// Path data as the absolute moves, lines and curves the Kotlin side draws.
fn outline(path: &str) -> String {
    path_data(&parse_path(path))
}

fn path_data(segments: &[Segment]) -> String {
    let mut data = String::new();
    for segment in segments {
        match *segment {
            Segment::MoveTo(x, y) => data.push_str(&format!("M {x} {y} ")),
            Segment::LineTo(x, y) => data.push_str(&format!("L {x} {y} ")),
            Segment::CurveTo(x1, y1, x2, y2, x, y) => data.push_str(&format!("C {x1} {y1} {x2} {y2} {x} {y} ")),
            Segment::Close => data.push_str("Z "),
        }
    }
    data
}

/// Reads the `x,y` that a canvas reports.
fn point(text: &str) -> Option<Point> {
    let (x, y) = text.split_once(',')?;
    Some(Point { x: x.parse().ok()?, y: y.parse().ok()? })
}

/// Shapes as the JSON that `CanvasView` draws. Reads the theme and the size
/// of texts, so an effect that calls it follows them.
fn drawing(shapes: &[Shape]) -> String {
    let _ = text_scale();
    let shape = |shape: &Shape| match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => uxv::json!({
            "path": path_data(segments),
            "fill": match fill {
                Some(Fill::Color(color)) => Some(argb(color.alpha(shape.opacity))),
                _ => None,
            },
            "shades": match fill {
                Some(Fill::Gradient(gradient)) => Some(shades(gradient, shape.opacity)),
                _ => None,
            },
            "stroke": stroke.map(|(_, color)| argb(color.alpha(shape.opacity))),
            "width": stroke.map_or(0.0, |(width, _)| width),
            "dash": dash,
        }),
        Mark::Label { text, at, size, weight, font, color, align } => uxv::json!({
            "text": text,
            "x": at.x,
            "y": at.y,
            "size": size,
            "weight": weight.number(),
            "fill": argb(color.alpha(shape.opacity)),
            "font": font.as_deref().or(theme().font_family()),
            "align": match align {
                Align::Start | Align::Stretch => 0,
                Align::Center => 1,
                Align::End => 2,
            },
        }),
    };
    uxv::Json::from(shapes.iter().map(shape).collect::<Vec<_>>()).to_string()
}

/// Applies what every visible element has: growing, fixed size, opacity.
fn apply_frame(view: &View, frame: &Frame) {
    if let Some(element) = frame.element_ref {
        act("keep", Some(view), None, element.id() as f64);
    }
    if frame.grow > 0.0 {
        set(view, "grow", None, frame.grow);
    }
    let sizes = [
        ("width", &frame.width),
        ("minWidth", &frame.min_width),
        ("maxWidth", &frame.max_width),
        ("height", &frame.height),
    ];
    for (name, size) in sizes {
        if let Some(size) = size {
            let target = view.clone();
            size.bind(move |size| set(&target, name, None, size));
        }
    }
    if let Some(opacity) = &frame.opacity {
        let target = view.clone();
        opacity.bind(move |opacity| set(&target, "opacity", None, opacity));
    }
    for (name, value) in [
        ("offsetX", &frame.offset_x),
        ("offsetY", &frame.offset_y),
        ("scale", &frame.scale),
        ("rotate", &frame.rotate),
        ("flip", &frame.flip),
        ("spin", &frame.spin),
        ("pulse", &frame.pulse),
    ] {
        if let Some(value) = value {
            let target = view.clone();
            value.bind(move |value| set(&target, name, None, value));
        }
    }
    // After the first values, which are simply there.
    if let Some(time) = frame.animate {
        set(view, "animate", None, time);
    }
    if let Some(label) = &frame.label {
        let target = view.clone();
        label.bind(move |label| set(&target, "label", Some(&label), 0.0));
    }
    if let Some(selected) = &frame.selected {
        let target = view.clone();
        selected.bind(move |selected| set(&target, "chosen", None, if selected { 1.0 } else { 0.0 }));
    }
    if let Some(appear) = frame.appear {
        set(view, "appear", Some(motion_name(appear)), 0.0);
    }
    if let Some(disappear) = frame.disappear {
        set(view, "disappear", Some(motion_name(disappear)), 0.0);
    }
}

fn motion_name(motion: Appear) -> &'static str {
    match motion {
        Appear::Fade => "fade",
        Appear::Rise => "rise",
        Appear::Grow => "grow",
    }
}

/// What a container element asks for, whichever kind it is.
struct Surface<'a> {
    kind: &'static str,
    children: &'a [Node],
    padding: Edges,
    gap: f64,
    align: Align,
    justify: Justify,
    background: &'a Option<Prop<Fill>>,
    /// The radius of the upper and of the lower corners.
    corners: (f64, f64),
    borders: Edges,
    border_color: &'a Option<Prop<Color>>,
    shadow: f64,
    wrap: bool,
    animate_layout: Option<f64>,
    on_click: &'a Option<Rc<dyn Fn()>>,
    disabled: &'a Option<Prop<bool>>,
    on_long_press: &'a Option<Rc<dyn Fn()>>,
    on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
    on_pinch: &'a Option<Rc<dyn Fn(Pinch)>>,
    refresh: &'a Refresh,
    scrolling: &'a Scrolling,
}

/// Fills in a [`Surface`] from a `View`, `Row` or `ScrollView`.
macro_rules! container_of {
    ($kind:literal, $element:expr) => {
        container(Surface {
            kind: $kind,
            children: &$element.children,
            padding: $element.padding.edges(),
            gap: $element.gap,
            align: $element.align,
            justify: $element.justify,
            background: &$element.background,
            corners: $element.corners(),
            borders: $element.border_edges(),
            shadow: $element.shadow,
            wrap: $element.wrap,
            animate_layout: $element.animate_layout,
            border_color: &$element.border_color,
            on_click: &$element.on_click,
            disabled: &$element.disabled,
            on_long_press: &$element.on_long_press,
            on_drag: &$element.on_drag,
            on_pinch: &$element.on_pinch,
            refresh: &$element.refresh,
            scrolling: &$element.scrolling,
        })
    };
}

/// Connects a handle, and keeps the end in view.
fn follow_scrolling(native: &View, scrolling: &Scrolling) {
    if scrolling.stick_to_end {
        set(native, "stick", None, 1.0);
    }
    if let Some(handle) = scrolling.handle {
        let target = native.clone();
        handle.bind(move |place| {
            let (name, number) = match place {
                ScrollTo::Start => ("offset", 0.0),
                ScrollTo::End => ("end", 0.0),
                ScrollTo::Offset(points) => ("offset", points),
                ScrollTo::Row(row) => ("row", row as f64),
            };
            act("scrollTo", Some(&target), Some(name), number);
        });
    }
}

/// Adds a wheel for pulling down to something that scrolls.
fn on_refresh(native: &View, refresh: &Refresh) {
    let target = native.clone();
    if let Some(pulled) = refresh.connect(move || act("refreshed", Some(&target), None, 0.0)) {
        listen(native, "refresh", on_event(move |_, _| pulled()));
    }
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
    if settings.padding != Edges::default() {
        let Edges { top, bottom, start, end } = settings.padding;
        set(&native, "sides", Some(&format!("{start},{top},{end},{bottom}")), 0.0);
    }
    if settings.gap > 0.0 {
        set(&native, "gap", None, settings.gap);
    }
    if let Some(background) = settings.background {
        let (target, background) = (native.clone(), background.clone());
        effect(move || match background.current() {
            Fill::Color(color) => set(&target, "background", None, argb(color)),
            Fill::Gradient(gradient) => set(&target, "gradient", Some(&shades(&gradient, 1.0)), 0.0),
        });
    }
    let (above, below) = settings.corners;
    if above > 0.0 || below > 0.0 {
        set(&native, "corners", Some(&format!("{above},{below}")), 0.0);
    }
    if settings.shadow > 0.0 {
        set(&native, "shadow", None, settings.shadow);
    }
    if settings.wrap {
        set(&native, "wrap", None, 1.0);
    }
    if let Some(time) = settings.animate_layout {
        set(&native, "glide", None, time);
    }
    if settings.borders != Edges::default() {
        let Edges { top, bottom, start, end } = settings.borders;
        set(&native, "borders", Some(&format!("{start},{top},{end},{bottom}")), 0.0);
        bind_color(&native, "borderColor", &settings.border_color.clone().unwrap_or(Prop::Static(Color::Separator)));
    }
    if let Some(on_click) = settings.on_click.clone() {
        listen(&native, "click", on_event(move |_, _| on_click()));
    }
    if let Some(disabled) = settings.disabled {
        let target = native.clone();
        disabled.bind(move |disabled| set(&target, "usable", None, if disabled { 0.0 } else { 1.0 }));
    }
    if let Some(held) = settings.on_long_press.clone() {
        listen(&native, "longPress", on_event(move |_, _| held()));
    }
    if let Some(dragged) = settings.on_drag.clone() {
        // The number tells whether the finger has let go.
        let happened = move |place: Option<String>, done: f64| {
            let Point { x, y } = place.as_deref().and_then(point).unwrap_or_default();
            dragged(Drag { x, y, done: done != 0.0 });
        };
        listen(&native, "drag", on_event(happened));
    }
    if let Some(pinched) = settings.on_pinch.clone() {
        let happened = move |scale: Option<String>, done: f64| {
            let scale = scale.and_then(|scale| scale.parse().ok()).unwrap_or(1.0);
            pinched(Pinch { scale, done: done != 0.0 });
        };
        listen(&native, "pinch", on_event(happened));
    }
    on_refresh(&native, settings.refresh);
    follow_scrolling(&native, settings.scrolling);
    for child in settings.children {
        add(&native, &build_view(child));
    }
    native
}

/// Creates the Android view for one element and, recursively, its children.
fn build_view(node: &Node) -> View {
    let _inside = crate::inspect::enter(node);
    let view = build_element(node);
    if let Some(frame) = node.frame() {
        apply_frame(&view, frame);
    }
    view
}

/// A text with its look, still without a word.
fn text_view(text: &crate::Text) -> View {
    let native = create("text", None, 0.0);
    bind_text_size(&native, text.font_size, text.line_height, text.max_scale);
    set(&native, "weight", None, f64::from(text.weight.number()));
    bind_font(&native, text.font.clone());
    match text.align {
        Align::Center => set(&native, "align", None, 1.0),
        Align::End => set(&native, "align", None, 2.0),
        Align::Start | Align::Stretch => {}
    }
    if text.selectable {
        set(&native, "selectable", None, 1.0);
        bind_color(&native, "markColor", &Prop::Static(Color::Accent));
    }
    if text.max_lines > 0 {
        set(&native, "maxLines", None, f64::from(text.max_lines));
    }
    bind_color(&native, "color", &text.color.clone().unwrap_or(Prop::Static(Color::Text)));
    native
}

/// Builds a `Text` whose parts have looks of their own.
pub(crate) fn build_spans(text: &crate::Text) -> View {
    let native = text_view(text);
    if let Some(spans) = text.spans.clone() {
        let (target, weight, font, max_scale) = (native.clone(), text.weight, text.font.clone(), text.max_scale);
        let tapped = spans.clone();
        let tapped = on_event(move |_, number| {
            let on_click = tapped.current().into_iter().nth(number as usize).and_then(|span| span.on_click);
            if let Some(on_click) = on_click {
                on_click();
            }
        });
        listen(&native, "link", tapped);
        // Again too when the theme changes, for its colors and its font.
        effect(move || {
            let theme = theme();
            let family = font.as_deref().or(theme.font_family());
            let part = |span: &crate::Span| {
                uxv::json!({
                    "text": span.text,
                    "color": span.color.map(argb),
                    "background": span.background.map(argb),
                    // Android has one thing for both, so a part needs all of it.
                    "letters": (span.weight.is_some() || span.font.is_some()).then(|| {
                        uxv::json!({
                            "weight": span.weight.unwrap_or(weight).number(),
                            "font": span.font.as_deref().or(family),
                        })
                    }),
                    "size": span.font_size,
                    "maxScale": max_scale,
                    "italic": span.italic,
                    "underline": span.underline,
                    "strike": span.strike,
                    "link": span.on_click.is_some(),
                })
            };
            let parts = uxv::Json::from(spans.current().iter().map(part).collect::<Vec<_>>());
            set(&target, "spans", Some(&parts.to_string()), 0.0);
        });
    }
    native
}

fn build_element(node: &Node) -> View {
    match node {
        Node::View(view) => container_of!("column", view),
        Node::Row(row) => container_of!("row", row),
        Node::ScrollView(view) => container_of!("scroll", view),
        Node::Layers(layers) => container_of!("layers", layers),
        Node::Keyed(element) => late::keyed(element),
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
                act("places", Some(&target), None, 0.0);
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
        Node::Text(text) if text.spans.is_some() => late::spans(text),
        Node::Text(text) => {
            let native = text_view(text);
            let target = native.clone();
            text.content.bind(move |content| set(&target, "text", Some(&content), 0.0));
            native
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
        Node::Tabs(_) => missing("`Tabs` must be the root element of the app"),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`"),
        Node::Stack(_) => root_view(node),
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

pub(crate) fn build_list(list: &List) -> View {
    let native = create("list", None, 0.0);
    let id = fresh_id();
    LISTS.with_borrow_mut(|lists| {
        lists.insert(id, Rows { build: list.row.clone(), space: list.row_space(), rows: HashMap::new() });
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
        None => set(&native, "selectableRows", None, 0.0),
    }
    let inset = match list.separators {
        None | Some(Separators::Usual) => None,
        Some(Separators::None) => Some(-1.0),
        Some(Separators::Inset(start)) => Some(start.max(0.0)),
    };
    if let Some(inset) = inset {
        set(&native, "separators", None, inset);
    }
    if let Some((name, handler)) = list.on_swipe.clone() {
        set(&native, "swipeName", Some(&name), 0.0);
        listen(&native, "swipe", on_event(move |_, position| handler(position.max(0.0) as usize)));
    }
    if let Some(on_move) = list.on_move.clone() {
        let words = words();
        set(&native, "moveNames", Some(&format!("{}\n{}", words.move_up, words.move_down)), 0.0);
        let moved = move |from: Option<String>, to: f64| {
            if let Some(from) = from.and_then(|from| from.parse().ok()) {
                on_move(from, to.max(0.0) as usize);
            }
        };
        listen(&native, "move", on_event(moved));
    }
    on_refresh(&native, &list.refresh);
    follow_scrolling(&native, &list.scrolling);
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
