//! The server's side of the endpoints: who may call one, what answers it, and the
//! limits that keep one request from harming the others.
//!
//! ```
//! use uxide::{Layer, Next, Refusal, Request, Response, Service, endpoint, headless::wait_for};
//!
//! #[endpoint(GET, "/posts")]
//! pub fn posts() -> Vec<String>;
//! #[endpoint(POST, "/posts")]
//! pub fn add_post(title: String) -> String;
//!
//! pub struct Session { user: u32 }
//!
//! // A step stands before the handlers. It passes something on, or answers itself.
//! async fn require_session((): (), request: &Request, next: Next<Session>) -> Response {
//!     match request.bearer() {
//!         Some("a-good-token") => next.run(Session { user: 7 }).await,
//!         _ => Refusal::new(401, "Sign in first").into(),
//!     }
//! }
//!
//! let public = Layer::new();
//! let signed_in = public.step(require_session);
//! let service = Service::new()
//!     .on(posts::serve_in(&public, async |()| Ok(vec!["First".to_string()])))
//!     .on(add_post::serve_in(&signed_in, async |session, title| Ok(format!("{title} by {}", session.user))));
//!
//! assert_eq!(wait_for(service.answer(posts().into())).status, 200);
//! assert_eq!(wait_for(service.answer(add_post("Second".into()).into())).status, 401);
//! let request = add_post("Second".into()).header("Authorization", "Bearer a-good-token");
//! assert_eq!(wait_for(service.answer(request.into())).text(), "\"Second by 7\"");
//! ```
//!
//! With [`#[endpoints]`](crate::endpoints) the compiler also sees whether one is missing:
//!
//! ```
//! # use uxide::{Layer, endpoint, endpoints};
//! #[endpoints]
//! pub mod api {
//!     use uxide::endpoint;
//!
//!     #[endpoint(GET, "/posts")]
//!     pub fn posts() -> Vec<String>;
//!     #[endpoint(POST, "/posts")]
//!     pub fn add_post(title: String) -> String;
//! }
//!
//! let public = Layer::new();
//! let service = api::Handlers {
//!     posts: api::posts::serve_in(&public, async |()| Ok(vec![])),
//!     add_post: api::add_post::serve_in(&public, async |(), title| Ok(title)),
//! }
//! .service();
//! # assert_eq!(uxide::headless::wait_for(service.answer(api::posts().into())).status, 200);
//! ```
//!
//! ```compile_fail,E0063
//! # use uxide::{Layer, endpoints};
//! # #[endpoints]
//! # pub mod api {
//! #     use uxide::endpoint;
//! #     #[endpoint(GET, "/posts")]
//! #     pub fn posts() -> Vec<String>;
//! #     #[endpoint(POST, "/posts")]
//! #     pub fn add_post(title: String) -> String;
//! # }
//! # let public = Layer::new();
//! // error: missing field `add_post` in initializer of `Handlers`
//! let service = api::Handlers { posts: api::posts::serve_in(&public, async |()| Ok(vec![])) }.service();
//! ```
//!
//! And the handler of one endpoint is not that of another:
//!
//! ```compile_fail,E0308
//! # use uxide::{Layer, endpoints};
//! # #[endpoints]
//! # pub mod api {
//! #     use uxide::endpoint;
//! #     #[endpoint(POST, "/in")]
//! #     pub fn login();
//! #     #[endpoint(POST, "/out")]
//! #     pub fn logout();
//! # }
//! # let public = Layer::new();
//! let logout = || api::logout::serve_in(&public, async |()| Ok(()));
//! let service = api::Handlers { login: logout(), logout: logout() }.service();
//! ```
//!
//! A handler that wants a `Session` does not compile with a layer that has none:
//!
//! ```compile_fail,E0308
//! # use uxide::{Layer, Service, endpoint};
//! # #[endpoint(GET, "/posts")]
//! # pub fn posts() -> Vec<String>;
//! # pub struct Session { user: u32 }
//! let public = Layer::new();
//! let service = Service::new().on(posts::serve_in(&public, async |session: Session| Ok(vec![])));
//! ```

use std::any::Any;
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::alarm::Alarm;
use crate::feeds::{Chunks, Feed, Follow, Open, Permit};
use crate::platform::{Request, Response};
use crate::router::decode;

/// Names and values from an address.
type Values = Vec<(String, String)>;
type Working<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// ---------------------------------------------------------------------------
// Refusals and what goes to the log
// ---------------------------------------------------------------------------

/// Why a server does not do what it was asked for. The app gets the message as
/// the error, so write it for the person who uses the app.
///
/// Any other error becomes one with `?`. Then the app only hears that something
/// went wrong, and the reason goes to the [log of the server](on_server_error).
///
/// ```
/// # use uxide::Refusal;
/// fn read_price(text: &str) -> Result<f64, Refusal> {
///     if text.is_empty() {
///         return Err(Refusal::new(422, "Type a price"));
///     }
///     Ok(text.parse()?)
/// }
/// assert_eq!(read_price("").unwrap_err().message, "Type a price");
/// assert_eq!(read_price("x").unwrap_err().status, 500);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub message: String,
    /// For the log only.
    cause: Option<String>,
}

const WENT_WRONG: &str = "Something went wrong on the server";

impl Refusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Refusal { status, message: message.into(), cause: None }
    }

    /// A mistake of the server: the app gets a plain message with status 500, and
    /// `cause` goes to the log. `?` does the same for every error.
    pub fn internal(cause: impl fmt::Display) -> Self {
        Refusal { status: 500, message: WENT_WRONG.to_string(), cause: Some(cause.to_string()) }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

// Not an `Error` itself, since nothing could then turn every error into one.
impl<E: std::error::Error> From<E> for Refusal {
    fn from(error: E) -> Self {
        Refusal::internal(error)
    }
}

impl From<Refusal> for Response {
    fn from(refusal: Refusal) -> Response {
        if let Some(cause) = &refusal.cause {
            report(cause);
        }
        said(refusal.status, &json!({ "error": refusal.message }))
    }
}

impl From<Result<Response, Refusal>> for Response {
    fn from(result: Result<Response, Refusal>) -> Response {
        result.unwrap_or_else(Response::from)
    }
}

fn said(status: u16, body: &Value) -> Response {
    whole(status, body.to_string().into_bytes())
}

fn whole(status: u16, body: Vec<u8>) -> Response {
    Response::new(status).with_header("Content-Type", "application/json").with_body(body)
}

type Log = Box<dyn Fn(&str) + Send + Sync>;
static LOG: OnceLock<Log> = OnceLock::new();

/// Takes what a server does not tell its apps: why a handler failed or panicked.
/// Without it, that is printed to the standard error output. The first call counts.
///
/// ```
/// uxide::on_server_error(|message| println!("{message}")); // or `tracing::error!`
/// ```
pub fn on_server_error(log: impl Fn(&str) + Send + Sync + 'static) {
    let _ = LOG.set(Box::new(log));
}

pub(crate) fn report(message: &str) {
    match LOG.get() {
        Some(log) => log(message),
        None => eprintln!("{message}"),
    }
}

// ---------------------------------------------------------------------------
// Layers
// ---------------------------------------------------------------------------

type End<C> = Box<dyn FnOnce(C) -> Working<'static, Response> + Send>;

/// Who may call an endpoint, and what its handler knows: the steps before it. Give
/// each a name that says it, such as `public` and `signed_in`.
///
/// `C` is what the last step passes on. The handler gets it first.
pub struct Layer<C = ()> {
    run: Arc<Steps<C>>,
}

type Steps<C> = dyn Fn(Arc<Request>, End<C>) -> Working<'static, Response> + Send + Sync;

impl<C> Clone for Layer<C> {
    fn clone(&self) -> Self {
        Layer { run: self.run.clone() }
    }
}

impl Default for Layer {
    fn default() -> Self {
        Layer::new()
    }
}

impl Layer {
    /// Lets everybody in, and passes nothing on.
    pub fn new() -> Self {
        Layer::with(())
    }
}

impl<C: Clone + Send + Sync + 'static> Layer<C> {
    /// Lets everybody in, and passes on what every handler needs, such as the
    /// connections to a database.
    ///
    /// ```
    /// # use uxide::{Layer, Service, endpoint, headless::wait_for};
    /// # use std::sync::Arc;
    /// #[endpoint(GET, "/names")]
    /// fn names() -> Vec<String>;
    ///
    /// #[derive(Clone)]
    /// struct Shop { names: Arc<Vec<String>> }
    ///
    /// let public = Layer::with(Shop { names: Arc::new(vec!["Bread".to_string()]) });
    /// let service = Service::new().on(names::serve_in(&public, async |shop| Ok(shop.names.to_vec())));
    /// # assert_eq!(wait_for(service.answer(names().into())).text(), r#"["Bread"]"#);
    /// ```
    pub fn with(context: C) -> Self {
        Layer { run: Arc::new(move |_, end| end(context.clone())) }
    }
}

impl<C: Send + 'static> Layer<C> {
    /// This layer and one more step after it. A step is an `async fn` that gets what
    /// the one before it passed on, the request, and what comes next:
    ///
    /// ```
    /// # use uxide::{Layer, Next, Request, Response};
    /// async fn log<C>(context: C, request: &Request, next: Next<C>) -> Response {
    ///     let response = next.run(context).await;
    ///     println!("{} {}: {}", request.method, request.url, response.status);
    ///     response
    /// }
    /// let public = Layer::new().step(log);
    /// ```
    ///
    /// It can also return `Result<Response, Refusal>`, to use `?`.
    pub fn step<D: Send + 'static>(&self, step: impl for<'a> Step<'a, C, D> + 'static) -> Layer<D> {
        let (before, step) = (self.run.clone(), Arc::new(step));
        Layer {
            run: Arc::new(move |request, end| {
                let (step, own) = (step.clone(), request.clone());
                before(
                    request,
                    Box::new(move |context| Box::pin(async move { step.run(context, &own, Next(end)).await })),
                )
            }),
        }
    }
}

/// What stands behind a [step](Layer::step): the next one, or the handler.
#[must_use = "without `run`, no later step and no handler gets the request"]
pub struct Next<C>(End<C>);

impl<C> Next<C> {
    /// Goes on with `context`, and gives the answer.
    pub async fn run(self, context: C) -> Response {
        let work = (self.0)(context);
        work.await
    }
}

/// An `async fn(C, &Request, Next<D>) -> Response`, for [`Layer::step`].
#[diagnostic::on_unimplemented(
    message = "this is no step for a layer",
    label = "expected an `async fn(context, request: &Request, next: Next<…>) -> Response`",
    note = "its first argument is what the layer before it passes on: `()` after `Layer::new()`"
)]
pub trait Step<'a, C, D>: Send + Sync {
    #[doc(hidden)]
    fn run(&self, context: C, request: &'a Request, next: Next<D>) -> Working<'a, Response>;
}

impl<'a, C, D, F, W> Step<'a, C, D> for F
where
    F: Fn(C, &'a Request, Next<D>) -> W + Send + Sync,
    W: Future<Output: Into<Response>> + Send + 'a,
{
    fn run(&self, context: C, request: &'a Request, next: Next<D>) -> Working<'a, Response> {
        let work = self(context, request, next);
        Box::pin(async move { work.await.into() })
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// A request on its way to a handler.
#[doc(hidden)]
pub struct Given {
    pub request: Request,
    /// From the address, as text.
    texts: Values,
    /// From the body.
    body: Value,
}

impl Given {
    fn new(request: &Request, mut texts: Values) -> Result<Given, Refusal> {
        let (_, query) = place(&request.url);
        for (name, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
            texts.push((decode(name, true), decode(value, true)));
        }
        let body = match &request.body {
            Some(body) if !body.is_empty() => serde_json::from_slice(body)
                .map_err(|error| Refusal::new(400, format!("The body is not JSON: {error}")))?,
            _ => Value::Null,
        };
        Ok(Given { request: request.clone(), texts, body })
    }

    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Result<T, Refusal> {
        let wrong = |error: serde_json::Error| Refusal::new(400, format!("`{name}` is wrong: {error}"));
        if let Some((_, text)) = self.texts.iter().find(|(own, _)| own == name) {
            // A number can be meant as text, so text goes first.
            return serde_json::from_value(Value::String(text.clone()))
                .or_else(|_| serde_json::from_str(text))
                .map_err(wrong);
        }
        serde_json::from_value(self.body.get(name).cloned().unwrap_or_default()).map_err(wrong)
    }
}

/// What a handler has returned, on its way to the app.
#[doc(hidden)]
pub enum Outcome {
    Whole(Response),
    Stream(Box<dyn FnOnce(Option<String>) -> Box<dyn Follow> + Send>),
}

/// For `-> Post`.
#[doc(hidden)]
pub fn plain<T: Serialize>(answer: T) -> Result<Outcome, Refusal> {
    Ok(Outcome::Whole(whole(200, serde_json::to_vec(&answer)?)))
}

/// For `-> Result<Post, PostError>`. `text` is for apps that do not know this error.
#[doc(hidden)]
pub fn typed<T: Serialize, E: Serialize>(
    answer: Result<T, E>,
    text: impl FnOnce(&E) -> Option<String>,
) -> Result<Outcome, Refusal> {
    match answer {
        Ok(answer) => plain(answer),
        Err(error) => {
            let text = text(&error).unwrap_or_else(|| "The server refused this".to_string());
            let error = serde_json::to_value(&error)?;
            Ok(Outcome::Whole(said(422, &json!({ "error": text, "refused": error }))))
        }
    }
}

/// For `#[endpoint(STREAM, …)]`.
#[doc(hidden)]
pub fn fed<T: 'static>(feed: Feed<T>) -> Result<Outcome, Refusal> {
    Ok(Outcome::Stream(feed.open))
}

/// Finds the text of an error that has one. `(&&Text(&error)).text()` takes the
/// first of the two that fits the type, which only works where the type is known.
#[doc(hidden)]
pub struct Text<'a, E>(pub &'a E);

#[doc(hidden)]
pub trait HasText {
    fn text(&self) -> Option<String>;
}

impl<E: fmt::Display> HasText for &Text<'_, E> {
    fn text(&self) -> Option<String> {
        Some(self.0.to_string())
    }
}

#[doc(hidden)]
pub trait HasNoText {
    fn text(&self) -> Option<String>;
}

impl<E> HasNoText for Text<'_, E> {
    fn text(&self) -> Option<String> {
        None
    }
}

/// A stream leaves by the side, so that steps see a plain `Response`.
type Aside = Arc<Mutex<Option<Box<dyn Follow>>>>;

type Run = Arc<dyn Fn(Arc<Request>, Values, Aside) -> Working<'static, Response> + Send + Sync>;

const STREAM: &str = "text/event-stream";

/// One endpoint and what answers it, from `todo::serve_in(…)`. `E` is the name of the endpoint,
/// so that the handler of another one does not take its place.
pub struct Handler<E = ()> {
    own: Answers,
    endpoint: PhantomData<fn() -> E>,
}

impl<E> Clone for Handler<E> {
    fn clone(&self) -> Self {
        Handler { own: self.own.clone(), endpoint: PhantomData }
    }
}

#[derive(Clone)]
struct Answers {
    method: &'static str,
    path: String,
    run: Run,
    max_body: Option<usize>,
    time_limit: Option<Duration>,
}

impl<E> Handler<E> {
    #[doc(hidden)]
    pub fn new<C: Send + 'static, W: Future<Output: Send> + Send + 'static>(
        method: &'static str,
        path: &str,
        layer: &Layer<C>,
        handler: impl Fn(C, Given) -> Result<W, Refusal> + Send + Sync + 'static,
        finish: impl Fn(W::Output) -> Result<Outcome, Refusal> + Send + Sync + 'static,
    ) -> Self {
        let (layer, own) = (layer.clone(), Arc::new((handler, finish)));
        let run = move |request: Arc<Request>, texts: Values, aside: Aside| {
            let (own, given) = (own.clone(), request.clone());
            let end: End<C> = Box::new(move |context| {
                Box::pin(async move {
                    // Not before the steps: who may not ask, hears nothing about the arguments.
                    let outcome = match Given::new(&given, texts).and_then(|given| own.0(context, given)) {
                        Ok(work) => own.1(work.await),
                        Err(refusal) => Err(refusal),
                    };
                    match outcome {
                        Ok(Outcome::Whole(response)) => response,
                        Ok(Outcome::Stream(open)) => {
                            let after = given.header_value("Last-Event-ID").map(str::to_string);
                            *aside.lock().unwrap_or_else(PoisonError::into_inner) = Some(open(after));
                            Response::new(200)
                                .with_header("Content-Type", STREAM)
                                .with_header("Cache-Control", "no-store")
                        }
                        Err(refusal) => refusal.into(),
                    }
                })
            });
            (layer.run)(request, end)
        };
        let own = Answers {
            method: if method == "STREAM" { "GET" } else { method },
            path: path.to_string(),
            run: Arc::new(run),
            max_body: None,
            time_limit: None,
        };
        Handler { own, endpoint: PhantomData }
    }

    /// How many bytes the body of a request may have, in place of what the
    /// [`Service`](Service::max_body) says.
    pub fn max_body(mut self, bytes: usize) -> Self {
        self.own.max_body = Some(bytes);
        self
    }

    /// How long the handler and the steps before it may take, in place of what the
    /// [`Service`](Service::time_limit) says.
    pub fn time_limit(mut self, time: Duration) -> Self {
        self.own.time_limit = Some(time);
        self
    }
}

impl Answers {
    /// The values in the address, if it is one of this endpoint, and which parts of
    /// it are written out.
    fn fits(&self, method: &str, path: &str) -> Option<(Vec<bool>, Values)> {
        let (own, given): (Vec<_>, Vec<_>) = (self.path.split('/').collect(), path.split('/').collect());
        if self.method != method || own.len() != given.len() {
            return None;
        }
        let (mut written, mut values) = (Vec::new(), Vec::new());
        for (own, given) in own.into_iter().zip(given) {
            match value_name(own) {
                Some(name) if !given.is_empty() => values.push((name.to_string(), decode(given, false))),
                Some(_) => return None,
                None if own != given => return None,
                None => {}
            }
            written.push(value_name(own).is_none());
        }
        Some((written, values))
    }

    /// Whether both answer exactly the same addresses.
    fn is_same_place(&self, other: &Answers) -> bool {
        let parts = |own: &Answers| -> Vec<String> {
            own.path.split('/').map(|part| value_name(part).map_or(part, |_| "{}").to_string()).collect()
        };
        self.method == other.method && parts(self) == parts(other)
    }
}

/// `id` of `{id}`.
fn value_name(part: &str) -> Option<&str> {
    part.strip_prefix('{').and_then(|part| part.strip_suffix('}'))
}

/// The path and the query of an address, whole or not.
fn place(url: &str) -> (&str, &str) {
    let address = match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/", |start| &rest[start..]),
        None => url,
    };
    address.split_once('?').unwrap_or((address, ""))
}

// ---------------------------------------------------------------------------
// The service
// ---------------------------------------------------------------------------

/// The endpoints of a server. It knows no web framework: hand it the requests
/// of the one you use, and send back what it answers.
///
/// These limits hold without a word from you:
///
/// | | | To change it |
/// |---|---|---|
/// | The body of a request | 1 MB | [`max_body`](Service::max_body) |
/// | The time for an answer | 30 seconds | [`time_limit`](Service::time_limit) |
/// | Open streams of one person | 20 | [`max_streams`](Service::max_streams) |
/// | Open streams of all | 10,000 | [`max_streams`](Service::max_streams) |
/// | The time until an open stream has to pass the steps again | 5 minutes | [`stream_time`](Service::stream_time) |
///
/// A handler that panics is answered with 500, and the others go on.
#[derive(Clone)]
pub struct Service {
    handlers: Vec<Answers>,
    max_body: usize,
    time_limit: Duration,
    stream_time: Duration,
    streams: Arc<Open>,
    origins: Vec<String>,
}

impl Default for Service {
    fn default() -> Self {
        Service {
            handlers: Vec::new(),
            max_body: 1024 * 1024,
            time_limit: Duration::from_secs(30),
            stream_time: Duration::from_secs(5 * 60),
            streams: Arc::new(Open::new(20, 10_000)),
            origins: Vec::new(),
        }
    }
}

/// What to send back: the answer, and for an endpoint with `STREAM` what follows it.
pub struct Reply {
    /// The status, the headers and the body. The body of a stream is empty.
    pub response: Response,
    /// The body of a stream. Send each part on at once, and drop it when the
    /// connection ends.
    pub stream: Option<Chunks>,
}

impl Service {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an endpoint: `.on(todo::serve_in(&public, async |(), id| …))`.
    ///
    /// # Panics
    ///
    /// If there is one with the same method and address: only one could ever answer.
    pub fn on<E>(self, handler: Handler<E>) -> Self {
        self.with(handler.own)
    }

    fn with(mut self, handler: Answers) -> Self {
        assert!(
            !self.handlers.iter().any(|own| own.is_same_place(&handler)),
            "two handlers for {} {}",
            handler.method,
            handler.path
        );
        self.handlers.push(handler);
        self
    }

    /// Adds the endpoints of another service. Their layers and limits stay as they are.
    pub fn merge(self, other: Service) -> Self {
        self.nest("", other)
    }

    /// Adds the endpoints of another service with `prefix` in front of their
    /// addresses: for an app whose `http::set_base_url` ends in it.
    ///
    /// # Panics
    ///
    /// If the prefix is not like `/admin`.
    pub fn nest(mut self, prefix: &str, other: Service) -> Self {
        assert!(
            prefix.is_empty() || prefix.starts_with('/') && !prefix.ends_with('/'),
            "a prefix is like `/admin`, not `{prefix}`"
        );
        for mut handler in other.handlers {
            handler.path = format!("{prefix}{}", handler.path);
            handler.max_body.get_or_insert(other.max_body);
            handler.time_limit.get_or_insert(other.time_limit);
            self = self.with(handler);
        }
        self
    }

    /// How many bytes the body of a request may have. A larger one is answered with
    /// 413. For one endpoint: `add_photo::serve_in(…).max_body(10 << 20)`.
    pub fn max_body(mut self, bytes: usize) -> Self {
        self.max_body = bytes;
        self
    }

    /// How long a handler and the steps before it may take. Then the work is dropped
    /// where it waits, and the app gets 503. Code that computes without an `.await`
    /// cannot be stopped: that belongs on a thread of its own.
    pub fn time_limit(mut self, time: Duration) -> Self {
        self.time_limit = time;
        self
    }

    /// How many streams may be open at once: with the same `Authorization`, and all
    /// together. One more is answered with 429 or 503.
    pub fn max_streams(mut self, of_one: usize, of_all: usize) -> Self {
        self.streams = Arc::new(Open::new(of_one, of_all));
        self
    }

    /// After this time a stream ends, and the app opens it again and misses nothing.
    /// It passes the steps again then, so nobody listens for longer than this after
    /// their session has ended.
    pub fn stream_time(mut self, time: Duration) -> Self {
        self.stream_time = time;
        self
    }

    /// Lets pages of this address use the server from a browser, such as
    /// `https://app.example.com`; `*` is every page. Not needed for the apps of
    /// phones, nor for pages from this server.
    pub fn allow_origin(mut self, origin: &str) -> Self {
        self.origins.push(origin.trim_end_matches('/').to_string());
        self
    }

    /// How many bytes to read of the body of this request before giving up. Tell your
    /// web framework, so that it does not keep a larger one in memory.
    pub fn body_limit(&self, method: &str, url: &str) -> usize {
        self.find(method, url).map_or(self.max_body, |(handler, _)| handler.max_body.unwrap_or(self.max_body))
    }

    /// The answer to a request. The address can be whole or only a path. For
    /// endpoints with `STREAM` use [`reply`](Service::reply).
    pub fn answer(&self, request: Request) -> impl Future<Output = Response> + Send + 'static {
        let work = self.reply(request);
        async move {
            let Reply { response, stream } = work.await;
            match stream {
                Some(_) => Refusal::internal("a stream needs `Service::reply` in place of `answer`").into(),
                None => response,
            }
        }
    }

    /// Like [`answer`](Service::answer), also for streams.
    pub fn reply(&self, request: Request) -> impl Future<Output = Reply> + Send + 'static {
        let origin = self.allowed(&request);
        let asks = request.method == "OPTIONS" && request.header_value("Access-Control-Request-Method").is_some();
        let work = (!asks).then(|| self.work(request));
        async move {
            let mut reply = match work {
                Some(work) => work.await,
                // A browser asks first whether a page of another address may do this.
                None => Reply { response: Response::new(204), stream: None },
            };
            allow(&mut reply.response, origin.as_deref());
            if origin.is_some() {
                let headers = &mut reply.response.headers;
                let mut add = |name: &str, value: &str| headers.push((name.to_string(), value.to_string()));
                if asks {
                    add("Access-Control-Allow-Methods", "GET, POST, PUT, PATCH, DELETE");
                    // `*` would not include `Authorization`.
                    add("Access-Control-Allow-Headers", "*, Authorization, Content-Type, Last-Event-ID");
                    add("Access-Control-Max-Age", "600");
                }
            }
            reply
        }
    }

    /// An answer to a request that cannot be read.
    #[cfg(all(
        feature = "server",
        not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_desktop))
    ))]
    pub(crate) fn refuse(&self, request: &Request, refusal: Refusal) -> Reply {
        let mut response = refusal.into();
        allow(&mut response, self.allowed(request).as_deref());
        Reply { response, stream: None }
    }

    fn allowed(&self, request: &Request) -> Option<String> {
        let origin = request.header_value("Origin")?;
        self.origins.iter().find(|own| *own == "*" || own.eq_ignore_ascii_case(origin)).cloned()
    }

    fn find(&self, method: &str, url: &str) -> Option<(&Answers, Values)> {
        let (path, _) = place(url);
        // `/posts/new` goes before `/posts/{id}`, whichever was added first.
        let fitting = self.handlers.iter().filter_map(|own| Some((own, own.fits(method, path)?)));
        fitting.max_by(|(_, (a, _)), (_, (b, _))| a.cmp(b)).map(|(own, (_, values))| (own, values))
    }

    fn work(&self, request: Request) -> impl Future<Output = Reply> + Send + 'static {
        let place = format!("{} {}", request.method, place(&request.url).0);
        let found = self.find(&request.method, &request.url);
        let found = found.map(|(handler, values)| (handler.clone(), values));
        let limits = |handler: &Answers| {
            (handler.max_body.unwrap_or(self.max_body), handler.time_limit.unwrap_or(self.time_limit))
        };
        let (max_body, time_limit) = found.as_ref().map(|(handler, _)| limits(handler)).unwrap_or_default();
        let (streams, stream_time) = (self.streams.clone(), self.stream_time);
        async move {
            let refuse =
                |status, message: String| Reply { response: Refusal::new(status, message).into(), stream: None };
            let Some((handler, values)) = found else {
                return refuse(404, format!("There is no {place}"));
            };
            if request.body.as_ref().is_some_and(|body| body.len() > max_body) {
                return refuse(413, format!("This is too large: at most {max_body} bytes"));
            }
            let (request, aside) = (Arc::new(request), Aside::default());
            let (own, given) = (request.clone(), aside.clone());
            let work = Guarded {
                // `async`, so that a panic of the first step is caught as well.
                work: Box::pin(async move { (handler.run)(own, values, given).await }),
                until: Alarm::after(time_limit),
            };
            let response = match work.await {
                Ok(response) => response,
                Err(Ended::Panicked(message)) => {
                    report(&format!("{place}: a handler panicked: {message}"));
                    return refuse(500, WENT_WRONG.to_string());
                }
                Err(Ended::TooLong) => {
                    report(&format!("{place}: no answer after {time_limit:?}"));
                    return refuse(503, "The server took too long".to_string());
                }
            };
            // A step may have put another answer in the place of the stream.
            let is_stream = response.status == 200 && response.header("Content-Type") == Some(STREAM);
            let follow = aside.lock().unwrap_or_else(PoisonError::into_inner).take().filter(|_| is_stream);
            let Some(follow) = follow else {
                return Reply { response, stream: None };
            };
            match Permit::take(&streams, request.header_value("Authorization")) {
                Ok(permit) => Reply { response, stream: Some(Chunks::new(follow, permit, stream_time)) },
                Err(refusal) => Reply { response: refusal.into(), stream: None },
            }
        }
    }
}

/// Tells a browser that this page may read the answer.
fn allow(response: &mut Response, origin: Option<&str>) {
    let Some(origin) = origin else { return };
    let mut add = |name: &str, value: &str| response.headers.push((name.to_string(), value.to_string()));
    if origin != "*" {
        add("Vary", "Origin");
    }
    add("Access-Control-Allow-Origin", origin);
}

enum Ended {
    Panicked(String),
    TooLong,
}

/// Work that may neither panic into the server nor go on for ever.
struct Guarded {
    work: Working<'static, Response>,
    until: Alarm,
}

impl Future for Guarded {
    type Output = Result<Response, Ended>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        // The work is not touched again after a panic.
        match catch_unwind(AssertUnwindSafe(|| self.work.as_mut().poll(context))) {
            Ok(Poll::Ready(response)) => Poll::Ready(Ok(response)),
            Ok(Poll::Pending) => Pin::new(&mut self.until).poll(context).map(|()| Err(Ended::TooLong)),
            Err(panic) => Poll::Ready(Err(Ended::Panicked(message(&*panic)))),
        }
    }
}

fn message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(ToString::to_string);
    text.or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "without a message".to_string())
}
