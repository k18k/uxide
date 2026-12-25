//! Connections that stay open, and files on their way: WebSockets, downloads
//! and uploads with progress. The native halves are modules, like those of an
//! app.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use uxide_macros::native_module;

use crate::bytes::Bytes;
use crate::context::Context;
use crate::device::{PickedFile, file_name};
use crate::module::{Cancel, Events};
use crate::platform::{Request, Response, absolute, after, platform};
use crate::reactive::{Signal, effect, on_cleanup, signal, untrack};
use crate::window::app_active;

// ---------------------------------------------------------------------------
// WebSockets
// ---------------------------------------------------------------------------

/// Reports `{"open": true}`, `{"text": "…"}`, `{"bytes": "…"}` and, once at the
/// end, `{"closed": "why"}`.
#[native_module(ios = "UxideSockets", android = "dev.uxide.Sockets", web = "UxideSockets")]
trait Sockets {
    fn connect(id: u32, url: String) -> Events<Value>;
    fn send(id: u32, text: String);
    fn send_bytes(id: u32, bytes: Bytes);
}

/// A connection to a server, made with [`socket`], [`socket_text`] or
/// [`socket_bytes`].
#[derive(Clone, Copy)]
pub struct Socket {
    id: u32,
    open: Signal<bool>,
}

impl Socket {
    /// Whether messages can be sent now. Reactive: in an `effect` it is the
    /// place to say hello after every new connection.
    pub fn is_open(&self) -> bool {
        self.open.is_alive() && self.open.get()
    }

    /// Sends a value as JSON. Returns `false` without sending it while there
    /// is no connection.
    pub fn send(&self, message: &impl Serialize) -> bool {
        serde_json::to_string(message).is_ok_and(|text| self.send_text(text))
    }

    /// Sends a text as it is.
    pub fn send_text(&self, text: impl Into<String>) -> bool {
        let open = self.is_open_now();
        if open {
            Sockets::send(self.id, text).run();
        }
        open
    }

    /// Sends a binary message.
    pub fn send_bytes(&self, bytes: impl Into<Bytes>) -> bool {
        let open = self.is_open_now();
        if open {
            Sockets::send_bytes(self.id, bytes.into()).run();
        }
        open
    }

    fn is_open_now(&self) -> bool {
        self.open.is_alive() && self.open.get_untracked()
    }
}

/// What a server has sent.
enum Message {
    Text(String),
    Bytes(Vec<u8>),
}

/// What a connection needs to be made again.
struct Connection {
    id: u32,
    url: String,
    open: Signal<bool>,
    receive: Box<dyn Fn(Message)>,
    cancel: RefCell<Option<Cancel>>,
    /// How often it was lost without having been open in between.
    failures: Cell<u32>,
    /// Counts the attempts, to tell a late timer of an earlier one.
    attempt: Cell<u32>,
    /// Whether it waits before the next attempt.
    waiting: Cell<bool>,
}

impl Connection {
    fn connect(self: &Rc<Self>) {
        self.waiting.set(false);
        self.attempt.set(self.attempt.get() + 1);
        let weak = Rc::downgrade(self);
        let cancel = Sockets::connect(self.id, self.url.clone()).listen(move |event| {
            if let Some(connection) = weak.upgrade() {
                connection.happened(&event);
            }
        });
        self.cancel.replace(Some(cancel));
    }

    fn happened(self: &Rc<Self>, event: &Value) {
        if let Some(text) = event["text"].as_str() {
            (self.receive)(Message::Text(text.to_string()));
        } else if !event["bytes"].is_null() {
            if let Ok(Bytes(bytes)) = serde_json::from_value(event["bytes"].clone()) {
                (self.receive)(Message::Bytes(bytes));
            }
        } else if event["open"].as_bool() == Some(true) {
            self.failures.set(0);
            self.open.set(true);
        } else if !event["closed"].is_null() {
            self.close();
            self.open.set(false);
            self.wait();
        }
    }

    /// Tries again after 1, 2, 4… and at most 30 seconds.
    fn wait(self: &Rc<Self>) {
        let seconds = 2_u32.saturating_pow(self.failures.get()).min(30);
        self.failures.set(self.failures.get().saturating_add(1));
        self.waiting.set(true);
        let (weak, attempt) = (Rc::downgrade(self), self.attempt.get());
        after(seconds * 1000, move || {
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
    }
}

thread_local! {
    static LAST_SOCKET: Cell<u32> = const { Cell::new(0) };
}

/// Opens a WebSocket for as long as the screen (or `if` branch) that called
/// this is shown. `receive` runs on the main thread with every message, read
/// from JSON.
///
/// A lost connection is made again by itself, after a second at first and at
/// most every 30 seconds, and at once when the user comes back to the app.
/// Messages sent meanwhile by the server are lost, so load what was missed.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Chat() -> impl IntoView {
///     let lines = signal(Vec::<String>::new());
///     let chat = socket("wss://example.com/chat", move |line: String| lines.update(|lines| lines.push(line)));
///     ux! {
///         View {
///             for line in lines.get() { Text { "{line}" } }
///             Button { disabled: move || !chat.is_open(), on_click: move || { chat.send(&"Hello"); }, "Say hello" }
///         }
///     }
/// }
/// # let url = "wss://example.com/chat";
/// # let app = uxide::headless::Headless::mount(Chat);
/// # app.socket_open(url);
/// # app.click("Say hello");
/// # assert_eq!(app.socket_sent(url), ["\"Hello\""]);
/// # app.socket_receive(url, "\"Hi!\"");
/// # assert_eq!(app.texts(), ["Hi!"]);
/// ```
pub fn socket<T: DeserializeOwned>(url: impl Into<String>, receive: impl Fn(T) + 'static) -> Socket {
    let url = url.into();
    let from = url.clone();
    socket_text(url, move |text| match serde_json::from_str(&text) {
        Ok(message) => receive(message),
        // A mistake to find while developing; no reason to disturb a user.
        Err(error) if cfg!(debug_assertions) => {
            platform().show_error(&format!("Unexpected message from {from}: {error}\n\n{text}"));
        }
        Err(_) => {}
    })
}

/// Like [`socket`], for messages that are not JSON.
pub fn socket_text(url: impl Into<String>, receive: impl Fn(String) + 'static) -> Socket {
    open_socket(url.into(), move |message| match message {
        Message::Text(text) => receive(text),
        // Some servers send a text as bytes.
        Message::Bytes(bytes) => {
            if let Ok(text) = String::from_utf8(bytes) {
                receive(text);
            }
        }
    })
}

/// Like [`socket`], for binary messages, such as those of protobuf or
/// MessagePack. Send some with [`Socket::send_bytes`].
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Scanner(size: Signal<usize>) -> impl IntoView {
///     let scans = socket_bytes("wss://example.com/scans", move |scan| size.set(scan.len()));
///     effect(move || if scans.is_open() { scans.send_bytes(vec![1, 2]); });
///     ux! { Text { "{size} bytes" } }
/// }
/// # let url = "wss://example.com/scans";
/// # let app = uxide::headless::Headless::mount(|| ux! { Scanner { size: signal(0) } });
/// # app.socket_open(url);
/// # assert_eq!(app.socket_sent_bytes(url), [[1, 2]]);
/// # app.socket_receive_bytes(url, &[0, 255, 7]);
/// # assert_eq!(app.texts(), ["3 bytes"]);
/// ```
pub fn socket_bytes(url: impl Into<String>, receive: impl Fn(Vec<u8>) + 'static) -> Socket {
    open_socket(url.into(), move |message| match message {
        Message::Text(text) => receive(text.into_bytes()),
        Message::Bytes(bytes) => receive(bytes),
    })
}

fn open_socket(url: String, receive: impl Fn(Message) + 'static) -> Socket {
    let id = LAST_SOCKET.get() + 1;
    LAST_SOCKET.set(id);
    let context = Context::current();
    let open = signal(false);
    let url = absolute(url);
    let url = match url.strip_prefix("http") {
        Some(rest) => format!("ws{rest}"),
        None => url,
    };
    let connection = Rc::new(Connection {
        id,
        url,
        open,
        receive: Box::new(move |message| context.run(|| receive(message))),
        cancel: RefCell::new(None),
        failures: Cell::new(0),
        attempt: Cell::new(0),
        waiting: Cell::new(false),
    });
    connection.connect();
    let waiting = connection.clone();
    effect(move || {
        // The system closes connections in the background.
        if app_active() && waiting.waiting.get() {
            untrack(|| waiting.connect());
        }
    });
    on_cleanup(move || {
        connection.waiting.set(false);
        connection.close();
    });
    Socket { id, open }
}

// ---------------------------------------------------------------------------
// Files with progress
// ---------------------------------------------------------------------------

/// Both report `{"bytes": 10, "total": 100}` and, once at the end,
/// `{"file": …}`, `{"status": 200, "body": "…"}` or `{"error": "…"}`.
#[native_module(ios = "UxideTransfers", android = "dev.uxide.Transfers", web = "UxideTransfers")]
trait Transfers {
    fn download(url: String, method: String, headers: Vec<(String, String)>, name: String) -> Events<Value>;
    fn upload(url: String, method: String, headers: Vec<(String, String)>, file: String) -> Events<Value>;
}

/// How far a file is on its way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub bytes: u64,
    /// `None` when the server does not say how large the file is.
    pub total: Option<u64>,
}

impl Progress {
    /// From 0 to 1, if the size is known.
    pub fn fraction(&self) -> Option<f64> {
        self.total.filter(|total| *total > 0).map(|total| (self.bytes as f64 / total as f64).min(1.0))
    }
}

/// A download or an upload that runs. It goes on when this is dropped.
#[derive(Clone)]
pub struct Transfer(Rc<RefCell<Option<Cancel>>>);

impl Transfer {
    /// Stops it. Its `done` does not run then.
    pub fn cancel(&self) {
        let cancel = self.0.take();
        if let Some(cancel) = cancel {
            cancel();
        }
    }

    fn start(
        events: Events<Value, Transfers>,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(&Value) + 'static,
    ) -> Transfer {
        let transfer = Transfer(Rc::new(RefCell::new(None)));
        let (own, done) = (transfer.clone(), Cell::new(Some(done)));
        let cancel = events.listen(move |event| {
            if let Some(bytes) = event["bytes"].as_f64() {
                progress(Progress { bytes: bytes as u64, total: event["total"].as_f64().map(|total| total as u64) });
            } else if let Some(done) = done.take() {
                own.cancel();
                done(&event);
            }
        });
        transfer.0.replace(Some(cancel));
        transfer
    }
}

fn error_in(event: &Value) -> String {
    match event["status"].as_u64() {
        Some(status) => format!("The server answered {status}"),
        None => event["error"].as_str().unwrap_or("The connection was lost").to_string(),
    }
}

impl Request {
    /// Loads the answer into a file called `name` instead of the memory, so
    /// it may be large. `progress` runs a few times a second. The file lives
    /// as long as the app runs, like one that the user picked: show it, or
    /// hand it out with [`PickedFile::share`] or [`PickedFile::save`].
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// fn load_report(shown: Signal<String>) {
    ///     Request::get("https://example.com/report.pdf").download(
    ///         "report.pdf",
    ///         move |progress| shown.set(format!("{:.0} %", progress.fraction().unwrap_or(0.0) * 100.0)),
    ///         move |file| match file {
    ///             Ok(file) => file.share(),
    ///             Err(error) => shown.set(error),
    ///         },
    ///     );
    /// }
    /// ```
    pub fn download(
        self,
        name: &str,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(Result<PickedFile, String>) + 'static,
    ) -> Transfer {
        let request = self.with_defaults();
        let events = Transfers::download(request.url, request.method, request.headers, file_name(name));
        Transfer::start(events, progress, move |event| {
            done(match &event["file"] {
                Value::Null => Err(error_in(event)),
                file => Ok(PickedFile::from_answer(file)),
            });
        })
    }

    /// Sends a file as the body, straight from where it is, so it may be
    /// large. For a form with fields see [`Request::send_form`].
    pub fn upload(
        self,
        file: &PickedFile,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(Result<Response, String>) + 'static,
    ) -> Transfer {
        let mut request = self.with_defaults();
        if !request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("Content-Type")) && !file.mime.is_empty() {
            request = request.header("Content-Type", &file.mime);
        }
        let events = Transfers::upload(request.url, request.method, request.headers, file.url.clone());
        Transfer::start(events, progress, move |event| {
            done(match event["status"].as_u64() {
                Some(status) => Ok(Response {
                    headers: serde_json::from_value(event["headers"].clone()).unwrap_or_default(),
                    status: status as u16,
                    body: event["body"].as_str().unwrap_or_default().as_bytes().to_vec(),
                }),
                None => Err(error_in(event)),
            });
        })
    }
}
