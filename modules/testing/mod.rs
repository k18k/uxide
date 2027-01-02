//! Tests that run twice from one source: without a screen with `cargo test`,
//! and on the real views of a device with `uxide test`.

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::panic::Location;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context as Polling, Poll, Waker};

use uxide_macros::native_module;
use uxv::{Json, json};

use crate::headless::Headless;
use crate::platform::{HttpDone, Request, Response, env, guard, platform};
use crate::tasks::{sleep, start as start_task};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// The native half: it looks at the views from inside the app. Only an app
/// built by `uxide test` contains it.
#[native_module(ios = "UxideTesting", android = "dev.uxide.Testing", web = "UxideTesting", gtk = gtk, windows = windows, mac)]
trait Testing {
    /// Forgets what the app has stored.
    fn clear();
    /// Answers once the app takes touches: Android drops them while the app
    /// is still appearing.
    fn ready();
    /// Every element with a text or a label, as in [`Seen`].
    fn look() -> Vec<Json<'static>>;
    /// Scrolls so that this element of the last `look` is on the screen.
    fn show(index: usize);
    /// Replaces what is in the field with the focus. On iOS it only selects
    /// it, since there the keyboard types.
    fn type_text(text: String);
    /// A touch in a browser, where nobody touches from outside.
    fn touch(what: String, x: f64, y: f64);
    /// Chooses an option if a `<select>` lies there, whose list nothing on the
    /// page can touch. Says whether.
    fn pick(x: f64, y: f64, option: String) -> bool;
    /// A key of a keyboard in a browser.
    fn press_key(key: String, ctrl: bool, shift: bool, alt: bool);
    /// Tells the command about a panic, which ends the app in a browser.
    fn failed(message: String);
    /// What the user does to a call of the system: `answer`, `end`, `muted` or `unmuted`. Says whether there is one.
    fn press_call(what: String) -> bool;
    /// What the window of an app on a Mac shows, as a PNG in Base64.
    fn picture() -> String;
}

/// Nobody touches a page in a browser or a window on a Mac from outside: the app does it itself.
const TOUCHES_ITSELF: bool = cfg!(any(target_arch = "wasm32", target_abi = "macabi"));

type Run = Pin<Box<dyn Future<Output = ()>>>;

/// A test, as `#[uxide::tests]` hands it over.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Test {
    pub name: &'static str,
    pub run: fn(Driver) -> Run,
}

/// The app in a test, for a finger and a pair of eyes: it finds things by the
/// texts and labels that a user sees.
///
/// ```
/// # use uxide::prelude::*;
/// # #[component]
/// # fn App() -> impl IntoView {
/// #     let (name, sent) = (signal(String::new()), signal(false));
/// #     ux! { View {
/// #         TextInput { value: name, placeholder: "Name" }
/// #         Button { on_click: move || sent.set(true), "Send" }
/// #         if sent.get() { Text { "Hello, {name}!" } }
/// #     } }
/// # }
/// # fn main() { uxide::launch(App); }
/// #[uxide::tests(main)]
/// mod tests {
///     # use super::main;
///     use uxide::testing::Driver;
///
///     async fn greets_who_signs_in(app: Driver) {
///         app.type_into("Name", "Ada").await;
///         app.tap("Send").await;
///         app.see("Hello, Ada!").await;
///     }
/// }
/// ```
///
/// `cargo test` runs it without a device, in no time. `uxide test ios android
/// web mac` runs the same test with real touches on real views. Every function
/// waits up to five seconds for what it needs, and fails the test after that.
pub struct Driver(Way);

enum Way {
    Headless(Rc<Headless>),
    Screen,
}

/// An element on a real screen. Places are in what the system counts touches
/// in, sizes in points.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    index: usize,
    text: String,
    label: String,
    is_field: bool,
    is_shown: bool,
    place: (f64, f64),
    size: (f64, f64),
}

impl Seen {
    fn read(index: usize, seen: &Json<'_>) -> Seen {
        let text = |name: &str| seen[name].as_text().unwrap_or_default().to_string();
        let number = |name: &str| seen[name].as_number::<f64>().unwrap_or_default();
        Seen {
            index,
            text: text("text"),
            label: text("label"),
            is_field: seen["field"] == true,
            is_shown: seen["shown"] == true,
            place: (number("x"), number("y")),
            size: (number("width"), number("height")),
        }
    }

    fn is(&self, name: &str) -> bool {
        self.text == name || self.label == name
    }
}

/// How often to look for something, and how long to wait in between.
const TRIES: usize = 50;
const PAUSE: u32 = 100;

impl Driver {
    /// The app without a screen, for what only a test without a device can do,
    /// such as moving the clock. `None` on a device.
    pub fn headless(&self) -> Option<&Headless> {
        match &self.0 {
            Way::Headless(app) => Some(app),
            Way::Screen => None,
        }
    }

    async fn pause(&self) {
        match &self.0 {
            Way::Headless(app) => app.advance(PAUSE),
            Way::Screen => sleep(PAUSE).await,
        }
    }

    async fn look(&self) -> Vec<Seen> {
        let seen = Testing::look().await;
        seen.iter().enumerate().map(|(index, seen)| Seen::read(index, seen)).collect()
    }

    /// Waits until `look` finds something.
    async fn wait<T>(&self, mut look: impl AsyncFnMut() -> Option<T>) -> Option<T> {
        for _ in 0..TRIES {
            if let Some(found) = look().await {
                return Some(found);
            }
            self.pause().await;
        }
        None
    }

    async fn fail(&self, at: &Location<'_>, problem: &str) -> ! {
        let texts = self.texts().await;
        panic!("{at}: {problem}. On the screen: {texts:?}")
    }

    /// The place of an element that has stopped moving.
    async fn find(&self, at: &Location<'_>, name: &str, field: bool) -> (f64, f64) {
        let mut before = None;
        let found = self
            .wait(async || {
                let all = self.look().await;
                let fits = |seen: &&Seen| seen.is(name) && (seen.is_field || !field);
                // The last one is on top, for example in a sheet.
                let shown = all.iter().rev().find(|seen| fits(seen) && seen.is_shown);
                let found = shown.or_else(|| all.iter().rev().find(fits))?.clone();
                if !found.is_shown {
                    Testing::show(found.index).await;
                    return None;
                }
                let place = found.place;
                (before.replace(found.clone()) == Some(found)).then_some(place)
            })
            .await;
        match found {
            Some(place) => place,
            None => self.fail(at, &format!("nothing to touch is called \"{name}\"")).await,
        }
    }

    /// Taps what has this text or label: a button, a row, a tab, the button of
    /// a dialog. Scrolls there first if needed.
    #[track_caller]
    pub fn tap(&self, name: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if self.wait(async || app.press(name).then_some(())).await.is_none() {
                        self.fail(at, &format!("nothing to tap is called \"{name}\"")).await;
                    }
                }
                Way::Screen => touch(at, "tap", self.find(at, name, false).await).await,
            }
        }
    }

    /// Taps what the system shows over the app, such as its question for a permission: the first of these names that
    /// is there. Does nothing without a screen.
    #[doc(hidden)]
    #[track_caller]
    pub fn tap_system(&self, names: &[&str]) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if matches!(self.0, Way::Screen) && !TOUCHES_ITSELF {
                act(at, json!({ "act": "tap_system", "names": names })).await;
            }
        }
    }

    /// Like `tap_system`, but leaves the app first, so that it is behind when something comes.
    #[doc(hidden)]
    #[track_caller]
    pub fn leave_and_tap(&self, names: &[&str]) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if matches!(self.0, Way::Screen) && !TOUCHES_ITSELF {
                act(at, json!({ "act": "tap_system", "names": names, "leaves": true })).await;
            }
        }
    }

    /// Rests a finger on what has this text or label.
    #[track_caller]
    pub fn long_press(&self, name: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if self.wait(async || app.long_press(name).then_some(())).await.is_none() {
                        self.fail(at, &format!("nothing to press is called \"{name}\"")).await;
                    }
                }
                Way::Screen => touch(at, "press", self.find(at, name, false).await).await,
            }
        }
    }

    /// Types into the field with this placeholder or label, instead of what is
    /// in it.
    #[track_caller]
    pub fn type_into(&self, field: &str, text: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if self.wait(async || app.type_text(field, text).then_some(())).await.is_none() {
                        self.fail(at, &format!("no field is called \"{field}\"")).await;
                    }
                }
                Way::Screen => {
                    touch(at, "tap", self.find(at, field, true).await).await;
                    sleep(PAUSE).await;
                    Testing::type_text(text.to_string()).await;
                    if cfg!(target_os = "ios") && !TOUCHES_ITSELF {
                        act(at, json!({ "act": "type", "text": text })).await;
                    }
                }
            }
        }
    }

    /// Presses return in the field with this placeholder or label.
    #[track_caller]
    pub fn submit(&self, field: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if !app.submit(field) {
                        self.fail(at, &format!("no field is called \"{field}\"")).await;
                    }
                }
                Way::Screen => {
                    touch(at, "tap", self.find(at, field, true).await).await;
                    touch(at, "return", (0.0, 0.0)).await;
                }
            }
        }
    }

    /// Opens a `Select` or something with a `menu` by its text or label, and
    /// chooses an entry by its text.
    #[track_caller]
    pub fn choose(&self, control: &str, option: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if !app.choose(option) {
                        self.fail(at, &format!("nothing offers \"{option}\"")).await;
                    }
                }
                Way::Screen => {
                    let (x, y) = self.find(at, control, false).await;
                    if TOUCHES_ITSELF && Testing::pick(x, y, option.to_string()).await {
                        return;
                    }
                    touch(at, "tap", (x, y)).await;
                    touch(at, "tap", self.find(at, option, false).await).await;
                }
            }
        }
    }

    /// Presses a key of a real keyboard, for [`on_key`](crate::on_key) and
    /// [`shortcut`](crate::shortcut): `a`, `Enter`, `Ctrl+S`.
    #[track_caller]
    pub fn press_key(&self, keys: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    app.press_key(keys);
                }
                Way::Screen => {
                    let (key, ctrl, shift, alt) = crate::keys::parts(keys);
                    if TOUCHES_ITSELF {
                        Testing::press_key(key, ctrl, shift, alt).await;
                    } else {
                        act(at, json!({ "act": "key", "key": key, "ctrl": ctrl, "shift": shift, "alt": alt })).await;
                    }
                }
            }
        }
    }

    /// Goes back to the screen before.
    #[track_caller]
    pub fn back(&self) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            match &self.0 {
                Way::Headless(app) => {
                    if !app.back() {
                        self.fail(at, "there is no screen to go back to").await;
                    }
                }
                Way::Screen => {
                    // While it is open, Android closes only the keyboard.
                    platform().hide_keyboard();
                    sleep(300).await;
                    touch(at, "back", (0.0, 0.0)).await;
                    // Android sends it a longer way than a touch, which would overtake it.
                    sleep(300).await;
                }
            }
        }
    }

    async fn press_call(&self, at: &Location<'_>, what: &str, problem: &str) {
        if self.headless().is_none() && (TOUCHES_ITSELF || !cfg!(any(target_os = "ios", target_os = "android"))) {
            self.fail(at, "the system has calls only on iOS and Android").await;
        }
        let pressed = self.wait(async || {
            match &self.0 {
                Way::Headless(app) => app.press_call(what),
                Way::Screen => Testing::press_call(what.to_string()).await,
            }
            .then_some(())
        });
        if pressed.await.is_none() {
            self.fail(at, problem).await;
        }
    }

    /// Answers the call that [rings](crate::ringing::Ring::ring), as a tap on "Answer" on the screen of the system
    /// does.
    #[track_caller]
    pub fn answer_call(&self) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move { self.press_call(at, "answer", "no call rings").await }
    }

    /// Declines the call that rings, or hangs up the one that goes on, on the screen of the system. Android has one
    /// only for a call that rings.
    #[track_caller]
    pub fn end_call(&self) -> impl Future<Output = ()> {
        let at = Location::caller();
        let problem = match cfg!(target_os = "android") {
            true => "no call rings, and Android has no screen of its own for one that goes on",
            false => "the system has no call to end",
        };
        async move { self.press_call(at, "end", problem).await }
    }

    /// Mutes the call that goes on, or takes that back, on the screen of the system. Android has none for it.
    #[track_caller]
    pub fn mute_call(&self, on: bool) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if cfg!(target_os = "android") {
                self.fail(at, "Android has no screen of its own for a call that goes on, and nothing to mute it").await;
            }
            self.press_call(at, if on { "muted" } else { "unmuted" }, "the system has no call that goes on").await;
        }
    }

    /// Waits until a text or a label contains this.
    #[track_caller]
    pub fn see(&self, text: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if self.wait(async || self.shows(text).await.then_some(())).await.is_none() {
                self.fail(at, &format!("\"{text}\" does not appear")).await;
            }
        }
    }

    /// Waits until no text and no label contains this.
    #[track_caller]
    pub fn see_no(&self, text: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if self.wait(async || (!self.shows(text).await).then_some(())).await.is_none() {
                self.fail(at, &format!("\"{text}\" does not go away")).await;
            }
        }
    }

    async fn shows(&self, text: &str) -> bool {
        self.texts().await.iter().any(|own| own.contains(text))
    }

    /// Every text and label there is now, also those one has to scroll to. In
    /// a `List` only the rows near the screen exist.
    pub async fn texts(&self) -> Vec<String> {
        match &self.0 {
            Way::Headless(app) => app.everything(),
            Way::Screen => {
                let names = self.look().await.into_iter().flat_map(|seen| [seen.text, seen.label]);
                let mut names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
                // A button and the text in it say the same.
                names.dedup();
                names
            }
        }
    }

    /// The width and the height of what has this text or label, in points.
    /// `None` without a device, where nothing has a size.
    #[track_caller]
    pub fn size(&self, name: &str) -> impl Future<Output = Option<(f64, f64)>> {
        let at = Location::caller();
        async move {
            if self.headless().is_some() {
                return None;
            }
            let named = async || self.look().await.into_iter().find(|seen| seen.is(name));
            match self.wait(named).await {
                Some(seen) => Some(seen.size),
                None => self.fail(at, &format!("nothing is called \"{name}\"")).await,
            }
        }
    }

    /// Keeps a picture of the screen in `target/uxide`. Does nothing without a
    /// device and in a browser.
    #[track_caller]
    pub fn screenshot(&self, name: &str) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            if self.headless().is_none() && !cfg!(target_arch = "wasm32") {
                let png = if TOUCHES_ITSELF { Testing::picture().await } else { String::new() };
                act(at, json!({ "act": "screenshot", "name": name, "png": png })).await;
            }
        }
    }

    /// Answers the request for this address as soon as the app has sent it. In a
    /// test nothing goes to a server, on a device neither.
    #[track_caller]
    pub fn respond(&self, url: &str, result: Result<(u16, &str), &str>) -> impl Future<Output = ()> {
        let at = Location::caller();
        async move {
            let answered = self.wait(async || {
                match &self.0 {
                    Way::Headless(app) => app.respond(url, result),
                    Way::Screen => answer_held(url, result),
                }
                .then_some(())
            });
            if answered.await.is_none() {
                self.fail(at, &format!("the app does not ask for {url}")).await;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Without a screen
// ---------------------------------------------------------------------------

/// Runs a test in the memory of `cargo test`.
#[doc(hidden)]
pub fn run_headless(main: fn(), test: Test) {
    /// An hour of the app's time: whatever takes longer will never end.
    const PATIENCE: usize = 36_000;
    // Inside, as on a device: `main` may ask the platform for something, such as `env`.
    let app = Rc::new(Headless::mount(move || {
        main();
        let root = crate::take_launched().expect("the function with `#[uxide::main]` calls `uxide::launch`");
        root()
    }));
    let mut run = pin!((test.run)(Driver(Way::Headless(app.clone()))));
    let mut polling = Polling::from_waker(Waker::noop());
    let ended = (0..PATIENCE).any(|_| {
        let ended = run.as_mut().poll(&mut polling).is_ready();
        if !ended {
            app.advance(PAUSE);
        }
        ended
    });
    assert!(ended, "the test waits for something that never happens");
    let errors = app.errors();
    assert!(errors.is_empty(), "the app has shown an error: {}", errors.join("\n"));
}

// ---------------------------------------------------------------------------
// On a device
// ---------------------------------------------------------------------------

type Held = Vec<(Request, HttpDone)>;

thread_local! {
    /// The requests of the app that wait for `Driver::respond`; `None` outside
    /// of a test.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// The test that is running, for a panic.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// Whether the app takes touches by now.
    static IS_READY: Cell<bool> = const { Cell::new(false) };
}

/// Keeps a request back while a test is running on a device.
pub(crate) fn hold(request: Request, done: HttpDone) -> Option<(Request, HttpDone)> {
    HELD.with_borrow_mut(|held| match held {
        Some(held) => {
            held.push((request, done));
            None
        }
        None => Some((request, done)),
    })
}

/// Whether `uxide test` has started the app.
#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
pub(crate) fn is_running() -> bool {
    HELD.with_borrow(Option::is_some)
}

fn answer_held(url: &str, result: Result<(u16, &str), &str>) -> bool {
    let found = HELD.with_borrow_mut(|held| {
        let held = held.as_mut()?;
        let position = held.iter().position(|(request, _)| request.url == url)?;
        Some(held.remove(position))
    });
    let Some((_, done)) = found else {
        return false;
    };
    let answer = result.map(|(status, body)| Response::new(status).with_body(body)).map_err(str::to_string);
    guard(|| done(answer));
    true
}

/// Says something to `uxide test`, which answers when it is done.
fn tell(message: &Json<'static>, done: impl FnOnce(Result<Response, String>) + 'static) {
    let address = env("UXIDE_TEST_SERVER").unwrap_or_default();
    platform().http(Request::post(address).json(message), Box::new(done));
}

/// Something that only happens from outside the app: a real touch, a key.
async fn act(at: &Location<'_>, what: Json<'static>) {
    // Not at the start of the test: `keep_splash_while` can wait for a request, which the
    // test answers.
    if !IS_READY.replace(true) {
        Testing::ready().await;
    }
    let answer = crate::tasks::answer(|done| tell(&what, done)).await;
    match answer {
        Some(Ok(answer)) if answer.status == 200 => {}
        Some(Ok(answer)) => panic!("{at}: {}", answer.text()),
        Some(Err(error)) => panic!("{at}: lost the connection to `uxide test`: {error}"),
        None => {}
    }
}

async fn touch(at: &Location<'_>, what: &str, (x, y): (f64, f64)) {
    if TOUCHES_ITSELF {
        Testing::touch(what.to_string(), x, y).await;
    } else {
        act(at, json!({ "act": what, "x": x, "y": y })).await;
    }
}

/// Runs the test that `uxide test` asks for, on the app that `main` has just
/// launched.
#[doc(hidden)]
pub fn start(tests: &'static [Test]) {
    let Some(root) = crate::take_launched() else {
        return;
    };
    crate::launch(move || {
        // Opened by hand: then it is the app itself.
        let Some(name) = env("UXIDE_TEST_NAME") else {
            return root();
        };
        HELD.set(Some(Vec::new()));
        Testing::clear().run();
        #[cfg(target_arch = "wasm32")]
        std::panic::set_hook(Box::new(|info| Testing::failed(problem(&info.to_string()).to_string()).run()));
        let view = root();
        platform().timeout(
            0,
            Box::new(move || {
                start_task(run(tests, name));
            }),
        );
        view
    });
}

async fn run(tests: &'static [Test], name: String) {
    let Some(test) = tests.iter().find(|test| test.name == name) else {
        let names: Vec<_> = tests.iter().map(|test| test.name).collect();
        return tell(&json!({ "tests": names }), drop);
    };
    if cfg!(target_abi = "macabi") {
        // The window takes its size a moment after the first screen is in it.
        Testing::ready().await;
    }
    RUNNING.set(true);
    let mut work = (test.run)(Driver(Way::Screen));
    // It ends with the app when it fails.
    poll_fn(|polling| if RUNNING.get() { work.as_mut().poll(polling) } else { Poll::Ready(()) }).await;
    if RUNNING.replace(false) {
        tell(&json!({ "done": name }), drop);
    }
}

/// The message of a panic without this file, which is never the reason.
fn problem(message: &str) -> &str {
    match message.split_once('\n') {
        Some((place, problem)) if place.contains("testing.rs") => problem,
        _ => message,
    }
}

/// Something in the app or in the test has panicked.
pub(crate) fn panicked(message: &str) {
    if RUNNING.replace(false) {
        let mut report = json!({ "failed": problem(message) });
        if cfg!(target_abi = "macabi") {
            Testing::picture().then(move |png| {
                report = report.with("png", png);
                tell(&report, drop);
            });
        } else {
            tell(&report, drop);
        }
    }
}
