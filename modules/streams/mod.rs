//! Subscriptions: one message after the other from a procedure, over plain HTTP.
//!
//! Not a WebSocket, because a browser cannot send a header with one. So the token of
//! the user would have to go into the address, where it ends up in logs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use uxide_macros::native_module;
use uxv::Json;

use crate::context::Context;
use crate::module::Cancel;
use crate::platform::{Request, Response, after, now, platform, timestamp, unencrypted};
use crate::reactive::{Signal, effect, on_cleanup, signal, untrack};
use crate::rpc::{Call, Mounted, kind::IsSubscription, refusal};
use crate::window::app_active;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Reports `{"open": true}`, `{"text": "…"}` and, once at the end, `{"closed": "why"}`
/// or, without any of the others, `{"refused": 401, "body": "…"}`.
#[native_module(ios = "UxideStreams", android = "dev.uxide.Streams", web = "UxideStreams", gtk = gtk, windows = windows, mac)]
trait Streams {
    fn open(url: String, headers: Vec<(String, String)>, body: String) -> Events<Json<'static>>;
}

/// What listens to a procedure, from [`subscription`].
#[derive(Clone, Copy)]
pub struct Subscription {
    open: Signal<bool>,
    error: Signal<Option<String>>,
    start: Signal<Option<Rc<dyn Fn()>>>,
    again: Signal<u32>,
}

impl Subscription {
    /// Whether there is a connection now. Reactive.
    pub fn is_open(&self) -> bool {
        self.open.is_alive() && self.open.get()
    }

    /// Why the server does not let the app listen, such as "Sign in first". Then the
    /// app does not try again by itself, only with [`reopen`](Subscription::reopen).
    /// Reactive. A lost connection is no error.
    pub fn error(&self) -> Option<String> {
        self.error.is_alive().then(|| self.error.get()).flatten()
    }

    /// Runs when the messages begin anew: at the first connection, and when the app was
    /// away for so long that the server does not know any more what it has missed. Load
    /// there what the messages are about: `.on_start(|| invalidate(api::posts::list))`.
    pub fn on_start(self, run: impl Fn() + 'static) -> Self {
        self.start.set(Some(Rc::new(run)));
        self
    }

    /// Connects again now, for example after the user has signed in.
    pub fn reopen(&self) {
        if self.again.is_alive() {
            self.again.update(|times| *times += 1);
        }
    }
}

enum Told {
    Start,
    Message(String),
}

/// What a connection needs to be made again.
struct Connection {
    request: RefCell<Request>,
    /// The number of the last message, for the server.
    last: RefCell<Option<String>>,
    /// The part of a line that has arrived, and what the lines before it said.
    line: RefCell<String>,
    said: RefCell<(String, String, Option<String>)>,
    open: Signal<bool>,
    error: Signal<Option<String>>,
    tell: Box<dyn Fn(Told)>,
    cancel: RefCell<Option<Cancel>>,
    opened_at: Cell<Option<f64>>,
    /// How often it was lost without having been open in between.
    failures: Cell<u32>,
    /// Counts the attempts, to tell a late timer of an earlier one.
    attempt: Cell<u32>,
    /// Whether it waits before the next attempt.
    waiting: Cell<bool>,
}

impl Connection {
    fn connect(self: &Rc<Self>) {
        self.close();
        self.waiting.set(false);
        self.attempt.set(self.attempt.get() + 1);
        self.line.borrow_mut().clear();
        self.said.take();
        // Now, since the user may have signed in after the last attempt.
        let mut request = self.request.borrow().clone().with_defaults();
        if let Some(message) = unencrypted(&request.url) {
            return self.error.set(Some(message));
        }
        request = request.header("Accept", "text/event-stream");
        if let Some(last) = &*self.last.borrow() {
            request = request.header("Last-Event-ID", last);
        }
        let weak = Rc::downgrade(self);
        let body = String::from_utf8(request.body.unwrap_or_default()).unwrap_or_default();
        let cancel = Streams::open(request.url, request.headers, body).listen(move |event| {
            if let Some(connection) = weak.upgrade() {
                connection.happened(&event);
            }
        });
        self.cancel.replace(Some(cancel));
    }

    fn happened(self: &Rc<Self>, event: &Json<'_>) {
        if let Some(text) = event["text"].as_text() {
            self.read(text);
        } else if event["open"] == true {
            self.failures.set(0);
            self.opened_at.set(Some(now()));
            if self.error.get_untracked().is_some() {
                self.error.set(None);
            }
            self.open.set(true);
        } else if let Some(status) = event["refused"].as_number::<u64>() {
            self.close();
            let response = Response::new(status as u16).with_body(event["body"].as_text().unwrap_or_default());
            // Too many, or a server that is busy or being started: later it may work.
            if matches!(status, 408 | 429 | 500..) {
                self.wait();
            } else {
                self.error.set(Some(refusal(&response)));
            }
        } else {
            self.close();
            self.wait();
        }
    }

    /// Reads the lines of `text/event-stream`.
    fn read(&self, text: &str) {
        self.line.borrow_mut().push_str(text);
        loop {
            let attempt = self.attempt.get();
            let line = {
                let mut rest = self.line.borrow_mut();
                let Some(end) = rest.find('\n') else { return };
                let line: String = rest.drain(..=end).collect();
                line.trim_end_matches(['\n', '\r']).to_string()
            };
            if line.is_empty() {
                let (kind, data, id) = self.said.take();
                if let Some(id) = id {
                    self.last.replace(Some(id));
                }
                if kind == "start" {
                    (self.tell)(Told::Start);
                } else if !data.is_empty() {
                    (self.tell)(Told::Message(data));
                }
                // The code of the app may have closed it, or opened another one.
                if self.attempt.get() != attempt || self.cancel.borrow().is_none() {
                    return;
                }
                continue;
            }
            let (name, value) = line.split_once(':').unwrap_or((&line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            let mut said = self.said.borrow_mut();
            match name {
                "event" => said.0 = value.to_string(),
                "data" => {
                    if !said.1.is_empty() {
                        said.1.push('\n');
                    }
                    said.1.push_str(value);
                }
                "id" => said.2 = Some(value.to_string()),
                _ => {}
            }
        }
    }

    /// Tries again after 1, 2, 4… and at most 30 seconds, or a little earlier: when a
    /// server comes back, not all apps should ask it in the same moment.
    fn wait(self: &Rc<Self>) {
        // The server ends every stream after some minutes. Then nobody has to wait.
        let was_long_open = self.opened_at.take().is_some_and(|at| now() - at > 10_000.0);
        let seconds = 2_u32.saturating_pow(self.failures.get()).min(30);
        let early = (timestamp() as u64 % 500) as u32;
        let wait = if was_long_open { early } else { seconds * (1000 - early) };
        self.failures.set(self.failures.get().saturating_add(1));
        self.waiting.set(true);
        let (weak, attempt) = (Rc::downgrade(self), self.attempt.get());
        after(wait, move || {
            if let Some(connection) = weak.upgrade()
                && connection.waiting.get()
                && connection.attempt.get() == attempt
            {
                connection.connect();
            }
        });
    }

    fn close(&self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        if self.open.is_alive() && self.open.get_untracked() {
            self.open.set(false);
        }
    }
}

/// Listens to a procedure with `#[rpc::subscription]` for as long as the screen (or `if` branch) that
/// called this is shown. `receive` runs on the main thread with every message.
///
/// A lost connection is made again by itself, after about a second at first and at most
/// every 30 seconds, and at once when the user comes back to the app. The server then
/// sends what was missed; if it cannot, [`on_start`](Subscription::on_start) runs.
///
/// Give it the procedure, or a closure with arguments. When a signal that the closure reads
/// changes, it listens to the other one.
///
/// ```
/// # mod api {
/// #     use uxide::rpc;
/// #     #[rpc::root]
/// #     #[derive(Clone)]
/// #     pub struct App { pub lines: rpc::Topic<String> }
/// #     #[rpc::query]
/// #     pub async fn lines(app: App, room: u32) -> rpc::Result<Vec<String>> { Ok(vec![format!("Hello from {room}")]) }
/// #     #[rpc::subscription]
/// #     pub async fn new_lines(app: App, room: u32) -> rpc::Result<rpc::Feed<String>> { Ok(app.lines.feed()) }
/// #     rpc::router! { lines, new_lines }
/// # }
/// use uxide::prelude::*;
/// use uxide::rpc::{query, subscription};
///
/// #[component]
/// fn Chat(room: Signal<u32>) -> impl IntoView {
///     let all = query(move || api::lines(room.get()));
///     // The simplest way that is always right: load again what has changed.
///     subscription(move || api::new_lines(room.get()), |_| invalidate(api::lines))
///         .on_start(|| invalidate(api::lines));
///     ux! {
///         View { if let Load::Ready(all) = all.get() { for line in all { Text { "{line}" } } } }
///     }
/// }
/// # let lines = uxide::rpc::Topic::new();
/// # let server = api::router(api::App { lines: lines.clone() });
/// # let app = uxide::headless::Headless::mount(|| ux! { Chat { room: signal(1) } });
/// # app.answer_from(&server);
/// # lines.send("Hi".to_string());
/// # app.answer_from(&server);
/// # assert_eq!(app.texts(), ["Hello from 1"]);
/// ```
#[track_caller]
pub fn subscription<P: Mounted<Kind: IsSubscription>>(
    call: impl Fn() -> Call<P> + 'static,
    receive: impl Fn(P::Output) + 'static,
) -> Subscription {
    let stream = Subscription { open: signal(false), error: signal(None), start: signal(None), again: signal(0) };
    let (context, start) = (Context::current(), stream.start);
    let tell = move |told| {
        context.run(|| match told {
            Told::Start => {
                if let Some(start) = start.is_alive().then(|| start.get_untracked()).flatten() {
                    start();
                }
            }
            Told::Message(text) => match crate::data::told(&text) {
                Ok(message) => receive(message),
                // A mistake to find while developing; no reason to disturb a user.
                Err(error) if cfg!(debug_assertions) => {
                    platform().show_error(&format!("Unexpected message of a subscription: {error}\n\n{text}"));
                }
                Err(_) => {}
            },
        });
    };
    let connection = Rc::new(Connection {
        request: RefCell::new(Request::get("")),
        last: RefCell::default(),
        line: RefCell::default(),
        said: RefCell::default(),
        open: stream.open,
        error: stream.error,
        tell: Box::new(tell),
        cancel: RefCell::default(),
        opened_at: Cell::default(),
        failures: Cell::default(),
        attempt: Cell::default(),
        waiting: Cell::default(),
    });
    let own = connection.clone();
    effect(move || {
        stream.again.get();
        let request = call().request();
        untrack(|| {
            // The numbers of one call mean nothing to another.
            if *own.request.borrow() != request {
                own.last.take();
                own.request.replace(request);
            }
            own.failures.set(0);
            own.connect();
        });
    });
    let own = connection.clone();
    effect(move || {
        // The system closes connections in the background.
        if app_active() && own.waiting.get() {
            untrack(|| own.connect());
        }
    });
    on_cleanup(move || {
        connection.waiting.set(false);
        connection.close();
    });
    stream
}

/// The answer of a server in a test, as the native half tells it.
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
pub(crate) fn as_event(response: &Response, is_stream: bool) -> Json<'static> {
    use uxv::json;
    if is_stream { json!({ "open": true }) } else { json!({ "refused": response.status, "body": response.text() }) }
}

/// Takes what is complete: a piece can end in the middle of a letter.
#[cfg(any(uxide_gtk, uxide_windows))]
fn take_text(waiting: &mut Vec<u8>) -> String {
    let complete = match std::str::from_utf8(waiting) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => waiting.len(),
    };
    String::from_utf8_lossy(&waiting.drain(..complete).collect::<Vec<_>>()).into_owned()
}

#[cfg(all(test, any(uxide_gtk, uxide_windows)))]
mod pieces {
    use super::take_text;

    #[test]
    fn a_letter_that_is_cut_in_two_waits_for_its_end() {
        let whole = "zażółć".as_bytes();
        let mut waiting = whole[..3].to_vec();
        assert_eq!(take_text(&mut waiting), "za");
        waiting.extend_from_slice(&whole[3..]);
        assert_eq!(take_text(&mut waiting), "żółć");
        assert!(waiting.is_empty());
    }
}
