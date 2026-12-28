//! Native code without a view, called from Rust: Face ID, Bluetooth, a payment
//! library. The other half is written in Swift, Kotlin and JavaScript.
//!
//! ```
//! use uxide::headless::Headless;
//! use uxide::prelude::*;
//!
//! #[native_module(ios, android)]
//! trait Biometrics {
//!     fn unlock(reason: String) -> bool;
//! }
//!
//! #[component]
//! fn SignIn() -> impl IntoView {
//!     let open = signal(false);
//!     ux! {
//!         View {
//!             Button {
//!                 // The web has no such module, so say what happens there.
//!                 on_click: move || Biometrics::unlock("Sign in").or(|| false).then(move |ok| open.set(ok)),
//!                 "Unlock"
//!             }
//!             Text { text: move || if open.get() { "Open" } else { "Locked" }.to_string() }
//!         }
//!     }
//! }
//!
//! let app = Headless::mount(SignIn);
//! app.click("Unlock");
//! assert_eq!(app.native_calls(), [r#"Biometrics.unlock({"reason":"Sign in"})"#]);
//! app.reply_native("Biometrics.unlock", true);
//! assert_eq!(app.texts(), ["Open"]);
//! ```
//!
//! Every platform answers with the same text: `{"Ok": value}` or
//! `{"Err": "message"}`, as serde writes a `Result`.

use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::Rc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::context::Context;
use crate::platform::{guard, platform};
use crate::reactive::on_cleanup;

/// Whether a module has code for where this runs. A package learns that only then.
#[doc(hidden)]
#[inline]
pub fn is_here(compiled: bool, phones: &[&str]) -> bool {
    if cfg!(target_os = "wasi") {
        let name = crate::release::platform_name();
        name == "headless" || phones.contains(&name)
    } else {
        compiled
    }
}

/// A module that has code for the platform being compiled. Implemented by
/// `#[native_module]` from its list of platforms.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not work on the platform this is compiled for",
    label = "needs a fallback here",
    note = "say what happens without it: add `.or(|| value)` or `.otherwise(|| action())` before this, or `.or_nothing()` for events",
    note = "if the app is not meant for this platform, leave it out of `app.platforms` in uxide.toml"
)]
pub trait WorksHere {}

/// Stands for a module whose call has a fallback, so it works everywhere.
pub struct Anywhere;

impl WorksHere for Anywhere {}

/// Stops native code that is still running for a call.
pub type Cancel = Box<dyn FnOnce()>;

/// A call on its way to the platform.
pub struct NativeCall {
    /// The name in Rust.
    pub module: &'static str,
    /// The name of the Swift class.
    pub swift: &'static str,
    /// The full name of the Kotlin class.
    pub kotlin: &'static str,
    /// The name of the JavaScript object.
    pub js: &'static str,
    pub function: &'static str,
    /// A JSON object with the arguments by name.
    pub arguments: String,
    /// Whether the function sends values until it is cancelled, instead of
    /// one answer.
    pub events: bool,
    /// Takes the answer; many times for events. Call it on the main thread.
    pub reply: Rc<dyn Fn(&str)>,
}

/// What a generated function knows about its module.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Target {
    pub module: &'static str,
    pub swift: &'static str,
    pub kotlin: &'static str,
    pub js: &'static str,
    pub function: &'static str,
    /// Whether the module has code for this platform.
    pub here: bool,
}

/// One element on screen, for a native module to work with. Made by
/// [`element_ref`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementRef(u64);

/// A name for one built-in element, to hand to a native module:
///
/// ```
/// use uxide::prelude::*;
///
/// #[native_module(ios, android, web)]
/// trait Reader {
///     fn flash_scroll_bar(view: ElementRef);
/// }
///
/// #[component]
/// fn Terms() -> impl IntoView {
///     let terms = element_ref();
///     ux! {
///         View {
///             ScrollView { element_ref: terms, Text { "A long text" } }
///             Button { on_click: move || Reader::flash_scroll_bar(terms).run(), "Is there more?" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Terms);
/// # app.click("Is there more?");
/// # assert_eq!(app.native_calls().len(), 1);
/// ```
///
/// There `call.view("view")` in Swift and Kotlin is the native view, and in
/// JavaScript the argument is the DOM element itself.
pub fn element_ref() -> ElementRef {
    thread_local! {
        static LAST: Cell<u64> = const { Cell::new(0) };
    }
    LAST.set(LAST.get() + 1);
    ElementRef(LAST.get())
}

impl ElementRef {
    /// For backends: the number under which the native side keeps the view.
    pub fn id(self) -> u64 {
        self.0
    }
}

impl Serialize for ElementRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The native side recognizes it by this name.
        serializer.collect_map([("$element", self.0)])
    }
}

/// The arguments of a call, by name.
#[doc(hidden)]
#[derive(Default)]
pub struct Arguments(Map<String, Value>);

impl Arguments {
    pub fn with(mut self, name: &str, value: &impl Serialize) -> Self {
        self.0.insert(name.to_string(), serde_json::to_value(value).unwrap_or(Value::Null));
        self
    }
}

/// Takes the answer of a function in Rust, or each value of one that sends events. Runs it on the
/// main thread.
#[cfg(all(uxide_desktop, target_os = "linux"))]
pub type Reply<T> = Rc<dyn Fn(T)>;

/// A native function of a desktop app: Rust like the rest, so it gets the values as they are, and
/// nothing is turned into text on the way.
#[cfg(all(uxide_desktop, target_os = "linux"))]
type Direct<T> = Box<dyn FnOnce(Reply<T>) -> Cancel>;

type Decode<T> = fn(&str) -> Result<T, String>;

/// Reads the answer of a function that cannot fail: a failure is an error of
/// the module.
#[doc(hidden)]
pub fn decode_value<T: DeserializeOwned>(answer: &str) -> Result<T, String> {
    decode_result(answer).and_then(|result| result)
}

/// Reads the answer of a function that returns a `Result`.
#[doc(hidden)]
pub fn decode_result<T: DeserializeOwned>(answer: &str) -> Result<Result<T, String>, String> {
    serde_json::from_str(answer).map_err(|error| format!("unexpected answer ({error}): {answer}"))
}

struct Prepared<T> {
    target: Target,
    arguments: Arguments,
    decode: Decode<T>,
    #[cfg(all(uxide_desktop, target_os = "linux"))]
    direct: Option<Direct<T>>,
}

impl<T: 'static> Prepared<T> {
    fn new(target: Target, arguments: Arguments, decode: Decode<T>) -> Self {
        Prepared {
            target,
            arguments,
            decode,
            #[cfg(all(uxide_desktop, target_os = "linux"))]
            direct: None,
        }
    }

    #[cfg(all(uxide_desktop, target_os = "linux"))]
    fn direct(target: Target, direct: Direct<T>) -> Self {
        let decode: Decode<T> = |_| unreachable!("nothing is sent as text");
        Prepared { target, arguments: Arguments::default(), decode, direct: Some(direct) }
    }

    fn available(&self) -> bool {
        #[cfg(all(uxide_desktop, target_os = "linux"))]
        if self.direct.is_some() {
            return true;
        }
        self.target.here && platform().has_module(self.target.module)
    }

    fn start(self, events: bool, receive: impl Fn(T) + 'static) -> Cancel {
        #[cfg(all(uxide_desktop, target_os = "linux"))]
        if let Some(direct) = self.direct {
            return direct(Rc::new(move |value| guard(|| receive(value))));
        }
        let Prepared { target, arguments, decode, .. } = self;
        let reply = move |answer: &str| match decode(answer) {
            Ok(value) => guard(|| receive(value)),
            Err(error) => platform().show_error(&format!("{}.{}: {error}", target.module, target.function)),
        };
        crate::patches::inside::native_call(NativeCall {
            module: target.module,
            swift: target.swift,
            kotlin: target.kotlin,
            js: target.js,
            function: target.function,
            arguments: Value::Object(arguments.0).to_string(),
            events,
            reply: Rc::new(reply),
        })
    }
}

enum Fallback<T> {
    None,
    Value(Box<dyn FnOnce() -> T>),
    Action(Box<dyn FnOnce()>),
}

/// A call of a native function that has not started yet: [`Call::then`] or
/// [`Call::run`] starts it.
#[must_use = "a native call starts with `.then(|answer| ...)` or `.run()`"]
pub struct Call<M, T> {
    prepared: Prepared<T>,
    fallback: Fallback<T>,
    module: PhantomData<M>,
}

impl<M, T: 'static> Call<M, T> {
    #[doc(hidden)]
    pub fn new(target: Target, arguments: Arguments, decode: Decode<T>) -> Self {
        Call { prepared: Prepared::new(target, arguments, decode), fallback: Fallback::None, module: PhantomData }
    }

    #[cfg(all(uxide_desktop, target_os = "linux"))]
    #[doc(hidden)]
    pub fn direct(target: Target, start: impl FnOnce(Reply<T>) + 'static) -> Self {
        let start = Box::new(move |reply| {
            start(reply);
            Box::new(|| {}) as Cancel
        });
        Call { prepared: Prepared::direct(target, start), fallback: Fallback::None, module: PhantomData }
    }

    fn with(self, fallback: Fallback<T>) -> Call<Anywhere, T> {
        Call { prepared: self.prepared, fallback, module: PhantomData }
    }

    /// The answer on a platform without this module.
    pub fn or(self, value: impl FnOnce() -> T + 'static) -> Call<Anywhere, T> {
        self.with(Fallback::Value(Box::new(value)))
    }

    /// What to do instead on a platform without this module, such as asking
    /// for a password. The closure given to [`Call::then`] does not run there.
    pub fn otherwise(self, action: impl FnOnce() + 'static) -> Call<Anywhere, T> {
        self.with(Fallback::Action(Box::new(action)))
    }
}

impl<M, T: 'static> Call<M, T> {
    /// Starts the call; `done` runs on the main thread with the answer.
    pub fn then(self, done: impl FnOnce(T) + 'static)
    where
        M: WorksHere,
    {
        let context = Context::current();
        if !self.prepared.available() {
            match self.fallback {
                Fallback::Value(value) => done(value()),
                Fallback::Action(action) => action(),
                Fallback::None => platform().show_error(&format!(
                    "`{}` is not available here. Say what happens without it, with `.or` or `.otherwise`.",
                    self.prepared.target.module
                )),
            }
            return;
        }
        let done = Cell::new(Some(done));
        let _ = self.prepared.start(false, move |value| {
            // Only the first answer counts.
            if let Some(done) = done.take() {
                context.run(|| done(value));
            }
        });
    }

    /// Starts the call without waiting for its answer.
    pub fn run(self)
    where
        M: WorksHere,
    {
        self.then(|_| {});
    }
}

/// Values that native code sends over time: positions, messages, changes of
/// the connection. [`Events::each`] starts listening.
#[must_use = "listening starts with `.each(|value| ...)`"]
pub struct Events<T, M = Anywhere> {
    prepared: Prepared<T>,
    module: PhantomData<M>,
}

impl<T: 'static, M> Events<T, M> {
    #[doc(hidden)]
    pub fn new(target: Target, arguments: Arguments, decode: Decode<T>) -> Self {
        Events { prepared: Prepared::new(target, arguments, decode), module: PhantomData }
    }

    #[cfg(all(uxide_desktop, target_os = "linux"))]
    #[doc(hidden)]
    pub fn direct(target: Target, start: impl FnOnce(Reply<T>) -> Cancel + 'static) -> Self {
        Events { prepared: Prepared::direct(target, Box::new(start)), module: PhantomData }
    }

    /// Accepts that no values come on a platform without this module.
    pub fn or_nothing(self) -> Events<T, Anywhere> {
        Events { prepared: self.prepared, module: PhantomData }
    }
}

impl<T: 'static, M: WorksHere> Events<T, M> {
    /// Runs `receive` for every value until the returned function is called.
    pub(crate) fn listen(self, receive: impl Fn(T) + 'static) -> Cancel {
        if !self.prepared.available() {
            return Box::new(|| {});
        }
        let context = Context::current();
        self.prepared.start(true, move |value| context.run(|| receive(value)))
    }
}

impl<T: 'static, M> Events<T, M> {
    /// Runs `receive` for every value, on the main thread, for as long as
    /// the screen (or `if` branch) that called this is shown.
    pub fn each(self, receive: impl Fn(T) + 'static)
    where
        M: WorksHere,
    {
        if !self.prepared.available() {
            return;
        }
        let context = Context::current();
        let listening = Rc::new(Cell::new(true));
        let still = listening.clone();
        let cancel = self.prepared.start(true, move |value| {
            if still.get() {
                context.run(|| receive(value));
            }
        });
        on_cleanup(move || {
            listening.set(false);
            cancel();
        });
    }
}
