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
//! let service = Service::new().on(todo::serve(async |id| {
//!     if id == 7 { Ok(Todo { id, title: "Buy bread".into() }) } else { Err(Refusal::new(404, "No such todo")) }
//! }));
//!
//! // Both together in a test, without a network.
//! let app = uxide::headless::Headless::mount(|| ux! { Title { id: 7u32 } });
//! app.answer_from(&service);
//! assert_eq!(app.texts(), ["Buy bread"]);
//! ```

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::platform::{Request, Response};
use crate::query::{Query, QueryOptions, query_with};
use crate::router::{decode, encode};

/// An argument as JSON, for the code that `#[endpoint]` writes.
#[doc(hidden)]
pub fn value(argument: &impl Serialize) -> Value {
    serde_json::to_value(argument).unwrap_or(Value::Null)
}

/// Text stays as it is; everything else is written as JSON.
fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

fn has_body(method: &str) -> bool {
    !matches!(method, "GET" | "DELETE")
}

/// A request to an endpoint, from calling the function marked `#[endpoint]`.
///
/// Nothing is sent until `.await`, [`send`](Call::send) or a query. The base
/// address and headers are those of [`http`](crate::http).
#[must_use = "nothing is sent without `.await`, `send` or `query_endpoint`"]
pub struct Call<T> {
    request: Request,
    answer: PhantomData<fn() -> T>,
}

impl<T> Call<T> {
    #[doc(hidden)]
    pub fn new(method: &str, path: &str, arguments: Vec<(&str, Value)>) -> Self {
        let mut url = String::new();
        let mut rest: Map<String, Value> =
            arguments.into_iter().map(|(name, value)| (name.to_string(), value)).collect();
        for part in path.split('/').skip(1) {
            url.push('/');
            match part.strip_prefix('{').and_then(|part| part.strip_suffix('}')) {
                Some(name) => url.push_str(&encode(&plain(&rest.remove(name).unwrap_or_default()))),
                None => url.push_str(part),
            }
        }
        rest.retain(|_, value| !value.is_null());
        let mut request = Request::new(method, url);
        if has_body(method) {
            request = request.json(&rest);
        } else {
            for (index, (name, value)) in rest.iter().enumerate() {
                let sign = if index == 0 { '?' } else { '&' };
                request.url.push_str(&format!("{sign}{}={}", encode(name), encode(&plain(value))));
            }
        }
        Call { request, answer: PhantomData }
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

impl<T: DeserializeOwned + 'static> Call<T> {
    /// Sends the request; `done` runs on the main thread with the answer or the
    /// reason why there is none.
    pub fn send(self, done: impl FnOnce(Result<T, String>) + 'static) {
        self.request.send(move |result| {
            done(result.and_then(|response| {
                if (200..300).contains(&response.status) {
                    return response.json();
                }
                // What the server's `Refusal` says.
                let said = response.json::<Value>().ok().and_then(|body| Some(body["error"].as_str()?.to_string()));
                Err(said.unwrap_or_else(|| format!("The server answered {}", response.status)))
            }));
        });
    }
}

impl<T: DeserializeOwned + 'static> IntoFuture for Call<T> {
    type Output = Result<T, String>;
    type IntoFuture = crate::tasks::Reply<Result<T, String>>;

    fn into_future(self) -> Self::IntoFuture {
        crate::tasks::reply(|done| self.send(done))
    }
}

impl<T> From<Call<T>> for Request {
    fn from(call: Call<T>) -> Request {
        call.request
    }
}

/// Loads an endpoint and keeps the answer, like [`query`](crate::query). When a
/// signal that the closure reads changes, the query switches to the new address.
#[track_caller]
pub fn query_endpoint<T: DeserializeOwned + 'static>(call: impl Fn() -> Call<T> + 'static) -> Query<T> {
    query_endpoint_with(QueryOptions::default(), call)
}

/// Like [`query_endpoint`], with [`QueryOptions`].
#[track_caller]
pub fn query_endpoint_with<T: DeserializeOwned + 'static>(
    options: QueryOptions,
    call: impl Fn() -> Call<T> + 'static,
) -> Query<T> {
    let call = std::rc::Rc::new(call);
    let key = call.clone();
    query_with(move || key().key(), options, move || call().request)
}

// ---------------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------------

/// Why a server does not do what it was asked for. The app gets the message as
/// the error.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub message: String,
}

impl Refusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Refusal { status, message: message.into() }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

impl std::error::Error for Refusal {}

type Work = Pin<Box<dyn Future<Output = Result<Vec<u8>, Refusal>> + Send>>;

/// A request on its way to a handler.
#[doc(hidden)]
pub struct Given {
    pub request: Request,
    /// From the address, as text.
    texts: Vec<(String, String)>,
    /// From the body.
    body: Value,
}

impl Given {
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

/// One endpoint and what answers it, from `todo::serve(…)`.
#[derive(Clone)]
pub struct Handler {
    method: &'static str,
    path: &'static str,
    run: Arc<dyn Fn(Given) -> Work + Send + Sync>,
}

impl Handler {
    #[doc(hidden)]
    pub fn new<T, W>(
        method: &'static str,
        path: &'static str,
        handler: impl Fn(Given) -> Result<W, Refusal> + Send + Sync + 'static,
    ) -> Self
    where
        T: Serialize,
        W: Future<Output = Result<T, Refusal>> + Send + 'static,
    {
        let run = move |given: Given| -> Work {
            let work = handler(given);
            Box::pin(async move {
                let answer = work?.await?;
                serde_json::to_vec(&answer).map_err(|error| Refusal::new(500, error.to_string()))
            })
        };
        Handler { method, path, run: Arc::new(run) }
    }

    /// The values in the address, if it is one of this endpoint.
    fn fits(&self, method: &str, path: &str) -> Option<Vec<(String, String)>> {
        let (own, given): (Vec<_>, Vec<_>) = (self.path.split('/').collect(), path.split('/').collect());
        if self.method != method || own.len() != given.len() {
            return None;
        }
        let mut values = Vec::new();
        for (own, given) in own.into_iter().zip(given) {
            match own.strip_prefix('{').and_then(|own| own.strip_suffix('}')) {
                Some(name) if !given.is_empty() => values.push((name.to_string(), decode(given, false))),
                Some(_) => return None,
                None if own != given => return None,
                None => {}
            }
        }
        Some(values)
    }
}

/// The endpoints of a server. It knows no web framework: hand it the requests
/// of the one you use, and send back what it answers.
#[derive(Clone, Default)]
pub struct Service {
    handlers: Vec<Handler>,
}

impl Service {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an endpoint: `.on(todo::serve(async |id| …))`.
    pub fn on(mut self, handler: Handler) -> Self {
        self.handlers.push(handler);
        self
    }

    /// The answer to a request. The address can be whole or only a path.
    pub fn answer(&self, request: Request) -> impl Future<Output = Response> + Send + 'static {
        let work = self.find(request);
        async move {
            let result = match work {
                Ok(work) => work.await,
                Err(refusal) => Err(refusal),
            };
            let (status, body) = match result {
                Ok(body) => (200, body),
                Err(refusal) => {
                    (refusal.status, serde_json::json!({ "error": refusal.message }).to_string().into_bytes())
                }
            };
            Response::new(status).with_header("Content-Type", "application/json").with_body(body)
        }
    }

    fn find(&self, request: Request) -> Result<Work, Refusal> {
        let address = match request.url.split_once("://") {
            Some((_, rest)) => rest.find('/').map_or("/", |start| &rest[start..]),
            None => &request.url,
        };
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let found = self.handlers.iter().find_map(|own| Some((own, own.fits(&request.method, path)?)));
        let Some((handler, mut texts)) = found else {
            return Err(Refusal::new(404, format!("There is no {} {path}", request.method)));
        };
        for (name, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
            texts.push((decode(name, true), decode(value, true)));
        }
        let body = match &request.body {
            Some(body) if !body.is_empty() => serde_json::from_slice(body)
                .map_err(|error| Refusal::new(400, format!("The body is not JSON: {error}")))?,
            _ => Value::Null,
        };
        Ok((handler.run)(Given { request, texts, body }))
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::headless::{Headless, wait_for};
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Note {
        id: u32,
        text: String,
    }

    #[crate::endpoint(GET, "/folders/{folder}/notes")]
    pub fn notes(folder: String, newest: Option<u32>, word: Option<String>) -> Vec<Note>;

    #[crate::endpoint(POST, "/notes/{id}")]
    pub fn write(id: u32, text: String, tags: Vec<String>) -> Note;

    #[crate::endpoint(DELETE, "/notes/{id}")]
    pub fn remove(id: u32);

    fn service() -> Service {
        Service::new()
            .on(notes::serve(async |folder, newest, word| {
                Ok(vec![Note { id: newest.unwrap_or(1), text: format!("{folder} {word:?}") }])
            }))
            .on(write::serve_with(async |request: Request, id, text, tags| {
                let who = request.headers.iter().any(|(name, _)| name == "Authorization");
                if !who {
                    return Err(Refusal::new(401, "Sign in first"));
                }
                Ok(Note { id, text: format!("{text} {}", tags.join("+")) })
            }))
            .on(remove::serve(async |id| if id == 1 { Ok(()) } else { Err(Refusal::new(404, "No such note")) }))
    }

    fn ask(request: impl Into<Request>) -> (u16, String) {
        let response = wait_for(service().answer(request.into()));
        (response.status, response.text())
    }

    #[test]
    fn the_server_reads_what_the_app_wrote() {
        let call = notes("a/b ó".into(), Some(7), Some("10 & 2".into()));
        assert_eq!(call.key(), "/folders/a%2Fb%20%C3%B3/notes?newest=7&word=10%20%26%202");
        assert_eq!(ask(call), (200, r#"[{"id":7,"text":"a/b ó Some(\"10 & 2\")"}]"#.into()));
        // A word that looks like a number stays a word.
        assert!(ask(notes("a".into(), None, Some("42".into()))).1.contains("a Some"));
        let call = write(3, "Hi".into(), vec!["x".into(), "y".into()]).header("Authorization", "me");
        assert_eq!(ask(call), (200, r#"{"id":3,"text":"Hi x+y"}"#.into()));
        assert_eq!(ask(remove(1)), (200, "null".into()));
    }

    #[test]
    fn a_wrong_request_is_refused_with_a_reason() {
        assert_eq!(ask(Request::get("/nothing")).0, 404);
        assert_eq!(ask(Request::delete("https://example.com/notes/x")).0, 400);
        assert_eq!(ask(Request::post("/notes/1").json(&"no")).0, 400);
        assert_eq!(ask(remove(2)), (404, r#"{"error":"No such note"}"#.into()));
    }

    #[test]
    fn an_app_talks_to_its_server_in_a_test() {
        let app = Headless::mount(|| {
            let (folder, said) = (signal("work".to_string()), signal(String::new()));
            let found = query_endpoint(move || notes(folder.get(), None, None));
            ux! {
                View {
                    if let Load::Ready(notes) = found.get() { for note in notes { Text { text: note.text } } }
                    Text { text: said }
                    Button { on_click: move || folder.set("home".into()), "Home" }
                    Button {
                        on_click: async move || said.set(write(1, "x".into(), vec![]).await.unwrap_err()),
                        "Write"
                    }
                }
            }
        });
        assert_eq!(app.answer_from(&service()), 1);
        assert_eq!(app.texts(), ["work None", ""]);
        app.click("Home");
        app.click("Write");
        app.answer_from(&service());
        assert_eq!(app.texts(), ["home None", "Sign in first"]);
    }
}
