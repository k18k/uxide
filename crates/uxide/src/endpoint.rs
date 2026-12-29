//! One description of a server's addresses, used by the app and by the server.
//!
//! ```
//! use serde::{Deserialize, Serialize};
//! use uxide::prelude::*;
//!
//! #[derive(Clone, PartialEq, Serialize, Deserialize)]
//! pub struct Todo { pub id: u32, pub title: String }
//!
//! #[endpoint(GET, "/todos/{id}")]
//! pub fn todo(id: u32) -> Todo;
//!
//! // The app: the address, the type and the key of the cache are known.
//! #[component]
//! fn Title(id: u32) -> impl IntoView {
//!     let todo = query_endpoint(move || todo(id));
//!     ux! { View { if let Load::Ready(todo) = todo.get() { Text { text: todo.title } } } }
//! }
//!
//! // The server: the same function, from the other side.
//! let public = Layer::new();
//! let service = Service::new().on(todo::serve_in(&public, async |(), id| {
//!     if id == 7 { Ok(Todo { id, title: "Buy bread".into() }) } else { Err(Refusal::new(404, "No such todo")) }
//! }));
//!
//! // Both together in a test, without a network.
//! let app = uxide::headless::Headless::mount(|| ux! { Title { id: 7u32 } });
//! app.answer_from(&service);
//! assert_eq!(app.texts(), ["Buy bread"]);
//! ```

//!
//! [`service`](crate::service) has the server's side.

use std::fmt;
use std::marker::PhantomData;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub use crate::feeds::Feed;
use crate::platform::{Request, Response};
use crate::query::{Query, QueryOptions, query_from};
use crate::router::encode;
pub use crate::service::{Given, Handler, HasNoText, HasText, Layer, Refusal, Text, fed, plain, typed};

/// What `#[endpoint]` makes of a description. Use it through [`AnswerOf`] and
/// [`ErrorOf`].
pub trait Endpoint {
    type Answer;
    type Error;
    const METHOD: &'static str;
    const PATH: &'static str;
}

/// The type that an endpoint answers with, by the name of the endpoint:
/// `fn show(post: &AnswerOf<add_post>)`. For a stream it is the type of one message.
pub type AnswerOf<E> = <E as Endpoint>::Answer;

/// The error in the description of an endpoint, by the name of the endpoint. One
/// without an error of its own has [`Infallible`](std::convert::Infallible).
pub type ErrorOf<E> = <E as Endpoint>::Error;

/// Why an endpoint with an error of its own, `-> Result<Post, PostError>`, has no
/// answer.
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use uxide::headless::Headless;
/// use uxide::prelude::*;
///
/// #[derive(Serialize, Deserialize)]
/// enum PostError { TitleTaken, TooLong { most: usize } }
///
/// #[endpoint(POST, "/posts")]
/// fn add_post(title: String) -> Result<u32, PostError>;
///
/// #[component]
/// fn Add() -> impl IntoView {
///     let title = signal(String::from("A title that is too long"));
///     ux! {
///         Button {
///             on_click: async move || match add_post(title.get()).await {
///                 Ok(_) => invalidate("/posts"),
///                 Err(Failed::Refused(PostError::TitleTaken)) => alert("Not added", "This title is taken"),
///                 Err(Failed::Refused(PostError::TooLong { most })) => {
///                     alert("Not added", &format!("At most {most} letters"));
///                 }
///                 Err(Failed::Other(message)) => alert("Not added", &message),
///             },
///             "Add"
///         }
///     }
/// }
///
/// let service = Service::new().on(add_post::serve_in(&Layer::new(), async |(), title| {
///     if title.len() > 10 {
///         return Ok(Err(PostError::TooLong { most: 10 }));
///     }
///     Ok(Ok(1))
/// }));
/// let app = Headless::mount(Add);
/// app.click("Add");
/// app.answer_from(&service);
/// assert_eq!(app.dialogs(), ["Not added: At most 10 letters"]);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Failed<E> {
    /// What the handler has returned.
    Refused(E),
    /// No connection, a [`Refusal`] of the server, or an error that this version of
    /// the app does not know yet.
    Other(String),
}

impl<E: fmt::Display> fmt::Display for Failed<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Refused(error) => error.fmt(f),
            Failed::Other(message) => message.fmt(f),
        }
    }
}

impl<E: std::error::Error> std::error::Error for Failed<E> {}

/// What stands in the `Err` of a call: a text, or [`Failed`].
#[doc(hidden)]
pub trait Failure: Sized + 'static {
    fn new(message: String, refused: Option<Value>) -> Self;
}

impl Failure for String {
    fn new(message: String, _: Option<Value>) -> Self {
        message
    }
}

impl<E: DeserializeOwned + 'static> Failure for Failed<E> {
    fn new(message: String, refused: Option<Value>) -> Self {
        // An error that was added after this app was built is not a broken answer.
        let known = refused.and_then(|refused| serde_json::from_value(refused).ok());
        known.map_or(Failed::Other(message), Failed::Refused)
    }
}

/// The answer in a response, or what the server says in place of it.
fn read<T: DeserializeOwned, E: Failure>(result: Result<Response, String>) -> Result<T, E> {
    let response = result.map_err(|error| E::new(error, None))?;
    if (200..300).contains(&response.status) {
        return response.json().map_err(|error| E::new(error, None));
    }
    let (message, refused) = refusal(&response);
    Err(E::new(message, refused))
}

/// The message of a server that refuses, and the error of the endpoint.
pub(crate) fn refusal(response: &Response) -> (String, Option<Value>) {
    let mut body = response.json::<Value>().unwrap_or_default();
    let said = body["error"].as_str().map(str::to_string);
    let message = said.unwrap_or_else(|| format!("The server answered {}", response.status));
    (message, body.get_mut("refused").map(Value::take))
}

/// An argument as JSON, for the code that `#[endpoint]` writes.
#[doc(hidden)]
pub fn value<T: Serialize>(argument: &T) -> Value {
    serde_json::to_value(argument).unwrap_or(Value::Null)
}

/// Text stays as it is; everything else is written as JSON.
fn as_text(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

fn has_body(method: &str) -> bool {
    !matches!(method, "GET" | "DELETE")
}

fn request(method: &str, path: &str, arguments: Vec<(&str, Value)>) -> Request {
    let mut url = String::new();
    let mut rest: Map<String, Value> = arguments.into_iter().map(|(name, value)| (name.to_string(), value)).collect();
    for part in path.split('/').skip(1) {
        url.push('/');
        match part.strip_prefix('{').and_then(|part| part.strip_suffix('}')) {
            Some(name) => url.push_str(&encode(&as_text(&rest.remove(name).unwrap_or_default()))),
            None => url.push_str(part),
        }
    }
    rest.retain(|_, value| !value.is_null());
    let mut request = Request::new(method, url);
    if has_body(method) {
        return request.json(&rest);
    }
    for (index, (name, value)) in rest.iter().enumerate() {
        let sign = if index == 0 { '?' } else { '&' };
        request.url.push_str(&format!("{sign}{}={}", encode(name), encode(&as_text(value))));
    }
    request
}

/// A request to an endpoint, from calling the function marked `#[endpoint]`.
///
/// Nothing is sent until `.await`, [`send`](Call::send) or a query. The base
/// address and headers are those of [`http`](crate::http). The error is a text, or
/// [`Failed`] if the description has an error of its own.
#[must_use = "nothing is sent without `.await`, `send` or `query_endpoint`"]
pub struct Call<T, E = String> {
    request: Request,
    answer: PhantomData<fn() -> (T, E)>,
}

impl<T, E> Call<T, E> {
    #[doc(hidden)]
    pub fn new(method: &str, path: &str, arguments: Vec<(&str, Value)>) -> Self {
        Call { request: request(method, path, arguments), answer: PhantomData }
    }

    /// Adds a header to this request.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.request = self.request.header(name, value);
        self
    }

    /// What a query keeps the answer under: the address with its values, such as
    /// `/todos/7`. So `invalidate("/todos")` refreshes all that begin with it.
    pub fn key(&self) -> String {
        let body = self.request.body.as_deref().map(String::from_utf8_lossy).unwrap_or_default();
        format!("{}{body}", self.request.url)
    }
}

impl<T: DeserializeOwned + 'static, E: Failure> Call<T, E> {
    /// Sends the request; `done` runs on the main thread with the answer or the
    /// reason why there is none.
    pub fn send(self, done: impl FnOnce(Result<T, E>) + 'static) {
        self.request.send(move |result| done(read(result)));
    }
}

impl<T: DeserializeOwned + 'static, E: Failure> IntoFuture for Call<T, E> {
    type Output = Result<T, E>;
    type IntoFuture = crate::tasks::Reply<Result<T, E>>;

    fn into_future(self) -> Self::IntoFuture {
        crate::tasks::reply(|done| self.send(done))
    }
}

impl<T, E> From<Call<T, E>> for Request {
    fn from(call: Call<T, E>) -> Request {
        call.request
    }
}

/// A stream to open, from calling a function marked `#[endpoint(STREAM, …)]`. Give it
/// to [`stream_endpoint`](crate::stream_endpoint).
#[must_use = "nothing is opened without `stream_endpoint`"]
pub struct StreamCall<T> {
    pub(crate) request: Request,
    message: PhantomData<fn() -> T>,
}

impl<T> StreamCall<T> {
    #[doc(hidden)]
    pub fn new(path: &str, arguments: Vec<(&str, Value)>) -> Self {
        StreamCall { request: request("GET", path, arguments), message: PhantomData }
    }

    /// Adds a header to this request.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.request = self.request.header(name, value);
        self
    }
}

impl<T> From<StreamCall<T>> for Request {
    fn from(call: StreamCall<T>) -> Request {
        call.request
    }
}

/// Loads an endpoint and keeps the answer, like [`query`](crate::query). When a
/// signal that the closure reads changes, the query switches to the new address.
#[track_caller]
pub fn query_endpoint<T: DeserializeOwned + 'static, E: 'static>(call: impl Fn() -> Call<T, E> + 'static) -> Query<T> {
    query_endpoint_with(QueryOptions::default(), call)
}

/// Sends a change to an endpoint, one at a time, like [`mutation`](crate::mutation), and keeps
/// its types: `run_then` gets the answer, and `error()` is a text, or [`Failed`] if the
/// description has an error of its own.
///
/// ```
/// use uxide::prelude::*;
///
/// #[endpoint(POST, "/posts")]
/// fn add_post(title: String) -> u32;
///
/// #[component]
/// fn Add() -> impl IntoView {
///     let title = signal(String::from("Hello"));
///     let add = mutation_endpoint(add_post);
///     ux! {
///         Button {
///             on_click: move || add.run_then(title.get(), |id| alert("Added", &format!("Number {id}"))),
///             disabled: move || add.pending(),
///             "Add"
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Add);
/// # app.click("Add");
/// # app.respond("/posts", Ok((200, "7")));
/// # assert_eq!(app.dialogs(), ["Added: Number 7"]);
/// ```
///
/// With several arguments take a tuple:
/// `mutation_endpoint(|(id, title): (u32, String)| rename(id, title))`.
#[track_caller]
pub fn mutation_endpoint<I: 'static, T: DeserializeOwned + 'static, E: Failure + Clone>(
    call: impl Fn(I) -> Call<T, E> + 'static,
) -> crate::query::AsyncMutation<I, T, E> {
    crate::query::perform(async move |input| call(input).await)
}

/// Like [`query_endpoint`], with [`QueryOptions`]. Only a `GET` is sent again after a
/// failure, whatever the options say: another one may have done its work.
#[track_caller]
pub fn query_endpoint_with<T: DeserializeOwned + 'static, E: 'static>(
    options: QueryOptions,
    call: impl Fn() -> Call<T, E> + 'static,
) -> Query<T> {
    let call = std::rc::Rc::new(call);
    let key = call.clone();
    query_from(
        move || key().key(),
        options,
        move |done| {
            let request = call().request;
            let can_repeat = request.method == "GET";
            request.send(move |result| done(read(result), can_repeat));
        },
    )
}
