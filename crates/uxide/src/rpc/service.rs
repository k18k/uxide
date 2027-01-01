//! The server's side of the procedures: who may call one, and the limits that keep one request
//! from harming the others.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::Poll;
use std::time::Duration;

use uxv::made::{Alone, Entries, Object};
use uxv::{Check, Data, Errors, Json, Uxv};

use super::alarm::Alarm;
use super::call::{Mounted, Procedure};
use super::error::{Error, Never, OwnError, Reason, Refusal, WENT_WRONG};
use super::feeds::{Chunks, Feed, Follow, Open, Permit};
use crate::platform::{Request, Response};

#[doc(hidden)]
pub type Working<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// ---------------------------------------------------------------------------
// Refusals and what goes to the log
// ---------------------------------------------------------------------------

impl From<Refusal> for Response {
    fn from(refusal: Refusal) -> Response {
        if let Some(cause) = &refusal.cause {
            report(cause);
        }
        said(refusal.status, &refusal.message, None)
    }
}

impl From<Result<Response, Refusal>> for Response {
    fn from(result: Result<Response, Refusal>) -> Response {
        result.unwrap_or_else(Response::from)
    }
}

impl From<super::Result<Response>> for Response {
    fn from(result: super::Result<Response>) -> Response {
        result.unwrap_or_else(|error| refused(error).into())
    }
}

/// Of an error that cannot be one of its own.
fn refused(error: Error<Never>) -> Refusal {
    match error.0 {
        Reason::Own(never) => match never {},
        Reason::Refused(refusal) => refusal,
    }
}

/// The body of every refusal: a text, and what an app reads of it.
fn said(status: u16, text: &String, more: Option<(&str, String)>) -> Response {
    let mut body = String::new();
    Entries::write(&mut body, |entries| {
        entries.field("error", text);
        if let Some((name, json)) = more {
            entries.entry(name, |out| out.push_str(&json));
        }
    });
    whole(status, body.into_bytes())
}

fn whole(status: u16, body: Vec<u8>) -> Response {
    Response::new(status).with_header("Content-Type", "application/json").with_body(body)
}

type Log = Box<dyn Fn(&str) + Send + Sync>;
static LOG: OnceLock<Log> = OnceLock::new();

/// Takes what a server does not tell its apps: why a procedure failed or panicked.
/// Without it, that is printed to the standard error output. The first call counts.
///
/// ```
/// uxide::rpc::on_server_error(|message| println!("{message}")); // or `tracing::error!`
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
// Contexts
// ---------------------------------------------------------------------------

/// What comes after a middleware: the next one, or the procedure.
#[doc(hidden)]
pub type End<C> = Box<dyn FnOnce(C) -> Working<'static, Response> + Send>;

/// What a procedure gets as its first argument. `#[rpc::root]` and `#[rpc::middleware]` implement
/// it: one type comes from exactly one place, so the type says which checks a request has passed.
#[diagnostic::on_unimplemented(
    message = "no middleware makes the context `{Self}`",
    label = "a procedure cannot get this",
    note = "write one: `#[rpc::middleware] async fn check(app: App, request: &rpc::Request) -> rpc::Result<{Self}>`",
    note = "or put `#[rpc::root]` at `{Self}` if every request begins with it"
)]
pub trait Context: Sized + Send + 'static {
    /// Where the chain of middlewares begins.
    type Root: Context + Clone + Sync;
    #[doc(hidden)]
    fn pass(root: Self::Root, request: Arc<Request>, end: End<Self>) -> Working<'static, Response>;
}

/// The last argument of a middleware that wants to see the answer too:
///
/// ```
/// # mod api {
/// use uxide::rpc;
///
/// /// What the server begins with. No procedure takes it, so every one passes through `log`.
/// #[rpc::root]
/// #[derive(Clone)]
/// pub struct Start;
///
/// pub struct App;
///
/// #[rpc::middleware]
/// async fn log(_: Start, request: &rpc::Request, next: rpc::Next<App>) -> rpc::Response {
///     let response = next.run(App).await;
///     println!("{}: {}", request.url, response.status);
///     response.with_header("X-Seen", "yes")
/// }
///
/// #[rpc::query]
/// pub async fn hello(app: App) -> rpc::Result<String> {
///     Ok("Hello".into())
/// }
///
/// rpc::router! { hello }
/// # }
/// # let answer = uxide::headless::wait_for(api::router(api::Start).answer(api::hello().into()));
/// # assert_eq!((answer.header("X-Seen"), answer.text().as_str()), (Some("yes"), "\"Hello\""));
/// ```
///
/// It returns an `rpc::Response`, or an `rpc::Result<rpc::Response>` to use `?`. The answer of a
/// subscription is there as soon as it is open.
#[must_use = "without `run`, no later middleware and no procedure gets the request"]
pub struct Next<C>(End<C>);

impl<C> Next<C> {
    #[doc(hidden)]
    pub fn new(end: End<C>) -> Self {
        Next(end)
    }

    /// Goes on with `context`, and gives the answer.
    pub async fn run(self, context: C) -> Response {
        let work = (self.0)(context);
        work.await
    }
}

/// What a middleware without `next` returns.
#[doc(hidden)]
pub async fn made<C>(result: super::Result<C>, end: End<C>) -> Response {
    match result {
        Ok(context) => end(context).await,
        Err(error) => refused(error).into(),
    }
}

/// What a middleware with `next` returns.
#[doc(hidden)]
pub fn passed(answer: impl Into<Response>) -> Response {
    answer.into()
}

// ---------------------------------------------------------------------------
// Procedures
// ---------------------------------------------------------------------------

/// The input of a procedure on its way to it.
#[doc(hidden)]
pub struct Given {
    arguments: Object<'static>,
    at: Check,
    root: Arc<dyn Any + Send + Sync>,
}

impl Given {
    fn new(request: &Request, root: Arc<dyn Any + Send + Sync>) -> Result<Given, Refusal> {
        let not_json = |error: &dyn std::fmt::Display| Refusal::new(400, format!("The body is not JSON: {error}"));
        let text =
            std::str::from_utf8(request.body.as_deref().unwrap_or_default()).map_err(|error| not_json(&error))?;
        let body = match text {
            "" => Json::object(),
            text => Json::parse(text).map_err(|error| not_json(&error))?.into_owned(),
        };
        let mut at = Check::default();
        let Some(arguments) = Object::open(body, &mut at) else {
            return Err(Refusal::new(400, "The body has to be an object with the arguments"));
        };
        Ok(Given { arguments, at, root })
    }

    /// What every request begins with, for the rules of the input.
    pub fn root(&self) -> Arc<dyn Any + Send + Sync> {
        self.root.clone()
    }

    /// Reads and checks an argument. What is wrong comes at the end, with all the others.
    pub fn read<T: Data>(&mut self, name: &'static str) -> Option<T> {
        let value = self.arguments.field(&[name], &mut self.at, T::missing, |json, at| T::read(json, at));
        if let Some(value) = &value {
            self.at.key(name, |at| value.walk(&Alone, at));
        }
        value
    }

    /// The arguments, or the answer that says what is wrong with them.
    pub fn end<T>(self, all: Option<T>) -> Result<T, Outcome> {
        self.at.end(all).map_err(|errors| wrong(&errors))
    }
}

/// The answer to an input that breaks its rules.
pub(super) fn wrong(errors: &Errors) -> Outcome {
    Outcome::Whole(said(422, &errors.to_string(), Some(("issues", errors.to_json()))))
}

/// What a procedure has returned, on its way to the app.
#[doc(hidden)]
pub enum Outcome {
    Whole(Response),
    Stream(Box<dyn FnOnce(Option<String>) -> Box<dyn Follow> + Send>),
}

#[doc(hidden)]
pub type Finished = Result<Outcome, Refusal>;

fn failed<E: OwnError>(error: Error<E>) -> Finished {
    match error.0 {
        Reason::Refused(refusal) => Err(refusal),
        // With a text for the apps that do not know this error.
        Reason::Own(error) => {
            let text = error.text().unwrap_or_else(|| "The server refused this".to_string());
            Ok(Outcome::Whole(said(422, &text, Some(("refused", error.to_json())))))
        }
    }
}

/// For a query and a mutation.
#[doc(hidden)]
pub fn plain<T: Uxv, E: OwnError>(result: super::Result<T, E>) -> Finished {
    match result {
        Ok(answer) => Ok(Outcome::Whole(whole(200, answer.to_json().into_bytes()))),
        Err(error) => failed(error),
    }
}

/// For a subscription.
#[doc(hidden)]
pub fn fed<T: 'static, E: OwnError>(result: super::Result<Feed<T>, E>) -> Finished {
    match result {
        Ok(feed) => Ok(Outcome::Stream(feed.open)),
        Err(error) => failed(error),
    }
}

/// The limits of one procedure, in place of those of the [`Service`].
#[doc(hidden)]
#[derive(Clone, Copy, Default)]
pub struct Limits {
    pub max_body: Option<usize>,
    pub time_limit: Option<Duration>,
    pub max_rules: Option<usize>,
}

/// The body of a procedure, which only a server has.
#[doc(hidden)]
pub trait Serve: Procedure {
    type Context: Context;
    fn limits() -> Limits;
    fn serve(context: Self::Context, given: Given) -> Working<'static, Finished>;
}

/// What `api::router(…)` takes.
#[doc(hidden)]
pub type RootOf<P> = <<P as Serve>::Context as Context>::Root;

/// A stream leaves by the side, so that a middleware sees a plain `Response`.
type Aside = Arc<Mutex<Option<Box<dyn Follow>>>>;

type Run = Arc<dyn Fn(Arc<Request>, Aside) -> Working<'static, Response> + Send + Sync>;

const STREAM: &str = "text/event-stream";

fn run<P: Serve>(root: RootOf<P>) -> Run {
    let shared: Arc<dyn Any + Send + Sync> = Arc::new(root.clone());
    Arc::new(move |request, aside| {
        let (given, shared) = (request.clone(), shared.clone());
        let end: End<P::Context> = Box::new(move |context| {
            Box::pin(async move {
                // Not before the middlewares: who may not ask, hears nothing about the input.
                let outcome = match Given::new(&given, shared) {
                    Ok(input) => P::serve(context, input).await,
                    Err(refusal) => Err(refusal),
                };
                match outcome {
                    Ok(Outcome::Whole(response)) => response,
                    Ok(Outcome::Stream(open)) => {
                        let after = given.header_value("Last-Event-ID").map(str::to_string);
                        *aside.lock().unwrap_or_else(PoisonError::into_inner) = Some(open(after));
                        Response::new(200).with_header("Content-Type", STREAM).with_header("Cache-Control", "no-store")
                    }
                    Err(refusal) => refusal.into(),
                }
            })
        });
        <P::Context as Context>::pass(root.clone(), request, end)
    })
}

#[derive(Clone)]
struct Served {
    run: Run,
    limits: Limits,
}

/// The path of an address, whole or not.
fn path(url: &str) -> &str {
    let address = match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/", |start| &rest[start..]),
        None => url,
    };
    address.split_once('?').map_or(address, |(path, _)| path)
}

// ---------------------------------------------------------------------------
// The service
// ---------------------------------------------------------------------------

/// The procedures of a server, from `api::router(…)`. It knows no web framework: give it to
/// `uxide::server::run`, or hand it the requests of the one you use, and send back what it answers.
///
/// Every call is a `POST` to `/rpc/` and the full name, such as `/rpc/account.sessions.list`, with the
/// input as JSON. Anything else is refused with 405.
///
/// These limits hold without a word from you:
///
/// | | | To change it |
/// |---|---|---|
/// | The body of a request | 1 MB | [`max_body`](Service::max_body) |
/// | The time for an answer | 30 seconds | [`time_limit`](Service::time_limit) |
/// | Open subscriptions of one person | 20 | [`max_streams`](Service::max_streams) |
/// | Open subscriptions of all | 10,000 | [`max_streams`](Service::max_streams) |
/// | The time until an open one has to pass the middlewares again | 5 minutes | [`stream_time`](Service::stream_time) |
///
/// The [rules](https://docs.uxide.dev/guide/server.html#rules-that-ask-the-server) of one input may ask the server 1000
/// times. For more: `#[rpc::mutation(max_rules = 5000)]`.
///
/// A procedure that panics is answered with 500, and the others go on.
#[derive(Clone)]
pub struct Service {
    procedures: HashMap<&'static str, Served>,
    max_body: usize,
    time_limit: Duration,
    stream_time: Duration,
    streams: Arc<Open>,
    origins: Vec<String>,
}

/// What to send back: the answer, and for a subscription what follows it.
pub struct Reply {
    /// The status, the headers and the body. The body of a subscription is empty.
    pub response: Response,
    /// The body of a subscription. Send each part on at once, and drop it when the
    /// connection ends.
    pub stream: Option<Chunks>,
}

impl Service {
    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Service {
            procedures: HashMap::new(),
            max_body: 1024 * 1024,
            time_limit: Duration::from_secs(30),
            stream_time: Duration::from_secs(5 * 60),
            streams: Arc::new(Open::new(20, 10_000)),
            origins: Vec::new(),
        }
    }

    /// For `rpc::router!`, which sees that no name is there twice.
    #[doc(hidden)]
    #[must_use]
    pub fn with<P: Mounted + Serve>(mut self, root: &RootOf<P>) -> Self {
        self.procedures.insert(P::NAME, Served { run: run::<P>(root.clone()), limits: P::limits() });
        self
    }

    /// How many bytes the body of a request may have. A larger one is answered with
    /// 413. For one procedure: `#[rpc::mutation(max_body = 10 << 20)]`.
    #[must_use]
    pub fn max_body(mut self, bytes: usize) -> Self {
        self.max_body = bytes;
        self
    }

    /// How long a procedure and the middlewares before it may take. Then the work is dropped
    /// where it waits, and the app gets 503. Code that computes without an `.await`
    /// cannot be stopped: that belongs on a thread of its own. For one procedure:
    /// `#[rpc::mutation(time_limit = Duration::from_secs(60))]`.
    #[must_use]
    pub fn time_limit(mut self, time: Duration) -> Self {
        self.time_limit = time;
        self
    }

    /// How many subscriptions may be open at once: with the same `Authorization`, and all
    /// together. One more is answered with 429 or 503.
    #[must_use]
    pub fn max_streams(mut self, of_one: usize, of_all: usize) -> Self {
        self.streams = Arc::new(Open::new(of_one, of_all));
        self
    }

    /// After this time a subscription ends, and the app opens it again and misses nothing.
    /// It passes the middlewares again then, so nobody listens for longer than this after
    /// their session has ended.
    #[must_use]
    pub fn stream_time(mut self, time: Duration) -> Self {
        self.stream_time = time;
        self
    }

    /// Lets pages of this address use the server from a browser, such as
    /// `https://app.example.com`; `*` is every page. Not needed for the apps of
    /// phones, nor for pages from this server.
    #[must_use]
    pub fn allow_origin(mut self, origin: &str) -> Self {
        self.origins.push(origin.trim_end_matches('/').to_string());
        self
    }

    /// How many bytes to read of the body of a request to this address before giving up. Tell
    /// your web framework, so that it does not keep a larger one in memory.
    pub fn body_limit(&self, url: &str) -> usize {
        self.find(url).and_then(|own| own.limits.max_body).unwrap_or(self.max_body)
    }

    /// The answer to a request. The address can be whole or only a path. For
    /// subscriptions use [`reply`](Service::reply).
    pub fn answer(&self, request: Request) -> impl Future<Output = Response> + Send + 'static {
        let work = self.reply(request);
        async move {
            let Reply { response, stream } = work.await;
            match stream {
                Some(_) => Refusal::internal("a subscription needs `Service::reply` in place of `answer`").into(),
                None => response,
            }
        }
    }

    /// Like [`answer`](Service::answer), also for subscriptions.
    pub fn reply(&self, request: Request) -> impl Future<Output = Reply> + Send + 'static {
        let origin = self.allowed(&request);
        // A browser asks first whether a page of another address may do this.
        let asks = request.method == "OPTIONS" && request.header_value("Access-Control-Request-Method").is_some();
        let work = (!asks).then(|| self.work(request));
        async move {
            let mut reply = match work {
                Some(work) => work.await,
                None => Reply { response: Response::new(204), stream: None },
            };
            allow(&mut reply.response, origin.as_deref());
            if asks && origin.is_some() {
                let headers = &mut reply.response.headers;
                let mut add = |name: &str, value: &str| headers.push((name.to_string(), value.to_string()));
                add("Access-Control-Allow-Methods", "POST");
                // `*` would not include `Authorization`.
                add("Access-Control-Allow-Headers", "*, Authorization, Content-Type, Last-Event-ID");
                add("Access-Control-Max-Age", "600");
            }
            reply
        }
    }

    /// An answer to a request that cannot be read.
    #[cfg(feature = "server")]
    pub(crate) fn refuse(&self, request: &Request, refusal: Refusal) -> Reply {
        let mut response = refusal.into();
        allow(&mut response, self.allowed(request).as_deref());
        Reply { response, stream: None }
    }

    fn allowed(&self, request: &Request) -> Option<String> {
        let origin = request.header_value("Origin")?;
        self.origins.iter().find(|own| *own == "*" || own.eq_ignore_ascii_case(origin)).cloned()
    }

    fn find(&self, url: &str) -> Option<&Served> {
        self.procedures.get(path(url).strip_prefix("/rpc/")?)
    }

    fn work(&self, request: Request) -> impl Future<Output = Reply> + Send + 'static {
        let place = path(&request.url).to_string();
        let found = self.find(&request.url).cloned();
        let limits = found.as_ref().map(|own| own.limits).unwrap_or_default();
        let (max_body, time_limit) =
            (limits.max_body.unwrap_or(self.max_body), limits.time_limit.unwrap_or(self.time_limit));
        let (streams, stream_time) = (self.streams.clone(), self.stream_time);
        async move {
            let refuse = |status, message: &str| Reply { response: Refusal::new(status, message).into(), stream: None };
            if request.method != "POST" || !place.starts_with("/rpc/") {
                let mut reply = refuse(405, "Every call is a POST to /rpc/ and the name of a procedure");
                reply.response = reply.response.with_header("Allow", "POST");
                return reply;
            }
            let Some(served) = found else {
                return refuse(404, &format!("There is no {place}"));
            };
            let size = request.body.as_ref().map_or(0, Vec::len);
            // A page of another address can send a form or plain text without asking first, and the
            // browser adds the cookies of the user. It cannot send JSON.
            if size > 0 && !is_json(&request) {
                return refuse(415, "The body has to be application/json");
            }
            if size > max_body {
                return refuse(413, &format!("This is too large: at most {max_body} bytes"));
            }
            let (request, aside) = (Arc::new(request), Aside::default());
            let (own, given) = (request.clone(), aside.clone());
            let work = Guarded {
                // `async`, so that a panic of the first middleware is caught as well.
                work: Box::pin(async move { (served.run)(own, given).await }),
                until: Alarm::after(time_limit),
            };
            let response = match work.await {
                Ok(response) => response,
                Err(Ended::Panicked(message)) => {
                    report(&format!("{place}: a procedure panicked: {message}"));
                    return refuse(500, WENT_WRONG);
                }
                Err(Ended::TooLong) => {
                    report(&format!("{place}: no answer after {time_limit:?}"));
                    return refuse(503, "The server took too long");
                }
            };
            // A middleware may have put another answer in the place of the stream.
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

fn is_json(request: &Request) -> bool {
    let kind = request.header_value("Content-Type").unwrap_or_default();
    kind.split(';').next().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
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

    fn poll(mut self: Pin<&mut Self>, context: &mut std::task::Context<'_>) -> Poll<Self::Output> {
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
