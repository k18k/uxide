//! The app's side of a procedure: to call it, to keep its answer, and to change something.

use std::cell::RefCell;
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use uxv::made::Entries;
use uxv::{Errors, Json, Uxv};

use super::error::{Error, OwnError};
use crate::context::Context;
use crate::data::{told, told_value};
use crate::platform::{Request, Response};
use crate::query::{Query, QueryOptions, query_from};
use crate::reactive::{Signal, signal};

/// What `#[rpc::query]`, `#[rpc::mutation]` and `#[rpc::subscription]` make of a function: a type with
/// its name, that knows what goes in and what comes out.
pub trait Procedure: 'static {
    /// The arguments without the context, as a tuple.
    type Input;
    /// The answer, or one message of a subscription.
    type Output: Uxv + 'static;
    type Error: OwnError;
    #[doc(hidden)]
    type Kind;
}

/// The type that a procedure answers with, by its name: `rpc::OutputOf<api::todos::add>`.
pub type OutputOf<P> = <P as Procedure>::Output;

/// The error of a procedure, by its name.
pub type ErrorOf<P> = <P as Procedure>::Error;

/// A procedure that is in the router, so it has an address.
#[diagnostic::on_unimplemented(
    message = "the procedure `{Self}` is not in the router",
    label = "nobody can call this",
    note = "add its name to `rpc::router! {{ … }}`: only what is there has an address"
)]
pub trait Mounted: Procedure {
    /// Such as `account.sessions.list`.
    const NAME: &'static str;
}

/// What `rpc::Result<T, E>` is made of.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this returns `{Self}` and not an `rpc::Result`",
    label = "write `rpc::Result<…>`",
    note = "`rpc::Result<Todo>`, or `rpc::Result<Todo, AddError>` with an error of its own"
)]
pub trait Returned {
    type Output;
    type Error;
}

impl<T, E> Returned for std::result::Result<T, Error<E>> {
    type Output = T;
    type Error = E;
}

/// What a subscription returns.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a subscription returns a feed and not `{Self}`",
    label = "write `rpc::Result<rpc::Feed<…>>`",
    note = "`Topic::feed` gives one: `Ok(app.news.feed())`"
)]
pub trait Messages {
    type Message;
}

impl<T> Messages for super::Feed<T> {
    type Message = T;
}

/// What a procedure is for. Each way to call one asks for the kind that fits.
#[doc(hidden)]
pub mod kind {
    pub enum Query {}
    pub enum Mutation {}
    pub enum Subscription {}

    #[diagnostic::on_unimplemented(
        message = "this needs a procedure with `#[rpc::query]`",
        label = "this procedure is a `{Self}`"
    )]
    pub trait IsQuery: AnswersOnce {}
    impl IsQuery for Query {}

    #[diagnostic::on_unimplemented(
        message = "this needs a procedure with `#[rpc::mutation]`",
        label = "this procedure is a `{Self}`"
    )]
    pub trait IsMutation: AnswersOnce {}
    impl IsMutation for Mutation {}

    #[diagnostic::on_unimplemented(
        message = "this needs a procedure with `#[rpc::subscription]`",
        label = "this procedure is a `{Self}`"
    )]
    pub trait IsSubscription {}
    impl IsSubscription for Subscription {}

    #[diagnostic::on_unimplemented(
        message = "a subscription has no single answer",
        label = "listen to it with `subscription(…, |message| …)`"
    )]
    pub trait AnswersOnce {}
    impl AnswersOnce for Query {}
    impl AnswersOnce for Mutation {}
}

/// An argument as JSON, for the code that the macros write. Nothing if it is left out.
#[doc(hidden)]
pub fn value<T: Uxv>(argument: &T) -> Option<String> {
    (!argument.is_missing()).then(|| argument.to_json())
}

/// A call on its way to the server, from calling a procedure: `api::todos::add(title)`.
///
/// Nothing is sent until `.await`, [`send`](Call::send) or one of [`query`](super::query()), [`mutation`](super::mutation()) and
/// [`subscription`](super::subscription()). The base address and the headers are those of
/// [`http`](crate::http).
#[must_use = "nothing is sent without `.await`, `send`, or `query`, `mutation` and `subscription`"]
pub struct Call<P> {
    /// The whole body: an object with an entry for each argument.
    input: String,
    headers: Vec<(String, String)>,
    procedure: PhantomData<fn() -> P>,
}

impl<P> Call<P> {
    #[doc(hidden)]
    pub fn new(arguments: Vec<(&str, Option<String>)>) -> Self {
        let mut input = String::new();
        Entries::write(&mut input, |entries| {
            for (name, value) in arguments {
                // What is not there is `None` on the other side too.
                if let Some(value) = value {
                    entries.entry(name, |out| out.push_str(&value));
                }
            }
        });
        Call { input, headers: Vec::new(), procedure: PhantomData }
    }

    /// Adds a header to this call.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

/// What the keys of all calls of a procedure begin with, whatever the input.
pub(crate) fn key_of<P: Mounted>() -> String {
    // The space is in no name: `todos.list` is not the beginning of `todos.list_all`.
    format!("/rpc/{} ", P::NAME)
}

impl<P: Mounted> Call<P> {
    /// What a query keeps the answer under, for [`set_query_data`](crate::set_query_data) and
    /// [`query_data`](crate::query_data): the name with the input.
    pub fn key(&self) -> String {
        format!("{}{}", key_of::<P>(), self.input)
    }

    pub(crate) fn request(self) -> Request {
        let mut request = Request::post(format!("/rpc/{}", P::NAME)).body("application/json", self.input);
        request.headers.extend(self.headers);
        request
    }
}

impl<P: Mounted<Kind: kind::AnswersOnce>> Call<P> {
    /// Sends the call; `done` runs on the main thread with the answer or the
    /// reason why there is none.
    pub fn send(self, done: impl FnOnce(std::result::Result<P::Output, Failed<P::Error>>) + 'static) {
        self.request().send(move |result| done(read(result).map_err(Reason::failed)));
    }
}

/// In `on_submit` of a [`Form`](crate::Form).
impl<P: Mounted<Kind: kind::AnswersOnce>> crate::forms::Submitted for Call<P> {
    type Answer = P::Output;
    const IS_SENT: bool = true;

    fn send(self, done: impl FnOnce(std::result::Result<P::Output, crate::forms::Refused>) + 'static) {
        self.send(move |result| {
            done(result.map_err(|failed| match failed {
                Failed::Invalid(errors) => crate::forms::Refused::Fields(errors),
                failed => crate::forms::Refused::Other(failed.to_string()),
            }));
        });
    }
}

impl<P: Mounted<Kind: kind::AnswersOnce>> IntoFuture for Call<P> {
    type Output = std::result::Result<P::Output, Failed<P::Error>>;
    type IntoFuture = crate::tasks::Reply<Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        crate::tasks::reply(|done| self.send(done))
    }
}

impl<P: Mounted> From<Call<P>> for Request {
    fn from(call: Call<P>) -> Request {
        call.request()
    }
}

// ---------------------------------------------------------------------------
// Answers
// ---------------------------------------------------------------------------

/// Why a call has no answer.
///
/// ```
/// # mod api {
/// #     use uxide::rpc;
/// #     #[derive(uxv::Uxv, rpc::Error)]
/// #     pub enum PostError { TitleTaken, TooLong { most: usize } }
/// #     #[rpc::root]
/// #     #[derive(Clone)]
/// #     pub struct App;
/// #     #[rpc::mutation]
/// #     pub async fn add(app: App, title: String) -> rpc::Result<u32, PostError> {
/// #         if title.len() > 10 { Err(PostError::TooLong { most: 10 }.into()) } else { Ok(1) }
/// #     }
/// #     rpc::router! { add }
/// # }
/// # use api::PostError;
/// use uxide::prelude::*;
/// use uxide::rpc::Failed;
///
/// async fn add(title: String) {
///     match api::add(title).await {
///         Ok(id) => alert("Added", &id),
///         Err(Failed::Refused(PostError::TitleTaken)) => alert("Not added", "This title is taken"),
///         Err(Failed::Refused(PostError::TooLong { most })) => alert("Not added", &format!("At most {most} letters")),
///         Err(Failed::Invalid(errors)) => alert("Not added", &errors), // a rule of the input
///         Err(Failed::Other(message)) => alert("Not added", &message), // no connection, or a `Refusal`
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! {
/// #     Button { on_click: async || add("A title that is too long".into()).await, "Add" }
/// # });
/// # app.click("Add");
/// # app.answer_from(&api::router(api::App));
/// # assert_eq!(app.dialogs(), ["Not added: At most 10 letters"]);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Failed<E> {
    /// The procedure's own error.
    Refused(E),
    /// The input breaks its rules, so the procedure did not run: everything that is wrong, each with the way to it,
    /// which begins with the name of the argument.
    Invalid(Errors),
    /// No connection, a `Refusal` of the server, or an error that this version of
    /// the app does not know yet.
    Other(String),
}

const REFUSED: &str = "The server refused this";

impl<E: OwnError> fmt::Display for Failed<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Refused(error) => f.write_str(error.text().as_deref().unwrap_or(REFUSED)),
            Failed::Invalid(errors) => errors.fmt(f),
            Failed::Other(message) => f.write_str(message),
        }
    }
}

impl<E: OwnError + fmt::Debug> std::error::Error for Failed<E> {}

/// For `?` in code whose error is a text, such as [`mutation_async`](crate::mutation_async).
impl<E: OwnError> From<Failed<E>> for String {
    fn from(failed: Failed<E>) -> String {
        failed.to_string()
    }
}

/// What the server says in place of an answer, before anybody asks for the type.
#[derive(Clone)]
struct Reason {
    message: String,
    refused: Option<Json<'static>>,
    issues: Option<Errors>,
}

impl Reason {
    fn other(message: String) -> Self {
        Reason { message, refused: None, issues: None }
    }

    fn failed<E: OwnError>(self) -> Failed<E> {
        if let Some(issues) = self.issues {
            return Failed::Invalid(issues);
        }
        // An error that was added after this app was built is not a broken answer.
        let known = self.refused.and_then(|refused| told_value(refused).ok());
        known.map_or(Failed::Other(self.message), Failed::Refused)
    }
}

fn read<T: Uxv>(result: std::result::Result<Response, String>) -> std::result::Result<T, Reason> {
    let response = result.map_err(Reason::other)?;
    if (200..300).contains(&response.status) {
        return told(&response.text()).map_err(|error| Reason::other(format!("Unexpected answer: {error}")));
    }
    Err(reason(&response))
}

/// The message of a server that refuses, and the error of the procedure.
fn reason(response: &Response) -> Reason {
    let text = response.text();
    let body = Json::parse(&text).unwrap_or(Json::Null);
    let said = body.get("error").and_then(Json::as_text).map(str::to_string);
    Reason {
        message: said.unwrap_or_else(|| format!("The server answered {}", response.status)),
        refused: body.get("refused").map(|refused| refused.clone().into_owned()),
        issues: body.get("issues").and_then(|issues| Errors::from_value(issues.clone()).ok()),
    }
}

/// Only the message.
pub(crate) fn refusal(response: &Response) -> String {
    reason(response).message
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

/// Loads from a procedure and keeps the answer: `query(api::todos::all)`, or with arguments
/// `query(move || api::todos::list(open_only.get()))`. When a signal that the closure reads changes,
/// the query switches to the other answer. [`invalidate`](crate::invalidate) takes the function too.
///
/// The [`query`](crate::query()) of the prelude is another one: it takes a key and any request.
#[track_caller]
pub fn query<P: Mounted<Kind: kind::IsQuery>>(call: impl Fn() -> Call<P> + 'static) -> Query<P::Output> {
    query_options(QueryOptions::default(), call)
}

/// Like [`query`](super::query()), with [`QueryOptions`].
#[track_caller]
pub fn query_options<P: Mounted<Kind: kind::IsQuery>>(
    options: QueryOptions,
    call: impl Fn() -> Call<P> + 'static,
) -> Query<P::Output> {
    let call = Rc::new(call);
    let key = call.clone();
    // A query changes nothing, so it may be asked again after a failure.
    let source = move |done: crate::query::Done<P::Output>| {
        call().send(move |result| done(result.map_err(String::from), true));
    };
    query_from(move || key().key(), options, source)
}

// ---------------------------------------------------------------------------
// Mutations
// ---------------------------------------------------------------------------

/// A procedure as the app sees it, with up to eight arguments, or a closure that calls one. `M` only
/// keeps the numbers of arguments apart; the compiler finds it by itself.
#[diagnostic::on_unimplemented(
    message = "expected a procedure, not `{Self}`",
    label = "expected the name of a function like `api::todos::add`, or a closure that calls one"
)]
pub trait Function<M>: 'static {
    type Procedure: Procedure;
    /// One argument as it is, and any other number as a tuple.
    type Input: 'static;
    #[doc(hidden)]
    fn call(&self, input: Self::Input) -> Call<Self::Procedure>;
}

macro_rules! function {
    ($input:ty, $given:pat => $($name:ident: $type:ident),*) => {
        impl<Own, P: Procedure, $($type: 'static),*> Function<fn($($type),*) -> P> for Own
        where
            Own: Fn($($type),*) -> Call<P> + 'static,
        {
            type Procedure = P;
            type Input = $input;

            fn call(&self, $given: Self::Input) -> Call<P> {
                self($($name),*)
            }
        }
    };
}

function!((), () => );
function!(A, a => a: A);
function!((A, B), (a, b) => a: A, b: B);
function!((A, B, C), (a, b, c) => a: A, b: B, c: C);
function!((A, B, C, D), (a, b, c, d) => a: A, b: B, c: C, d: D);
function!((A, B, C, D, E), (a, b, c, d, e) => a: A, b: B, c: C, d: D, e: E);
function!((A, B, C, D, E, F), (a, b, c, d, e, f) => a: A, b: B, c: C, d: D, e: E, f: F);
function!((A, B, C, D, E, F, G), (a, b, c, d, e, f, g) => a: A, b: B, c: C, d: D, e: E, f: F, g: G);
function!((A, B, C, D, E, F, G, H), (a, b, c, d, e, f, g, h) => a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H);

type Make<I, P> = Rc<dyn Fn(I) -> Call<P>>;

/// A change through a procedure, one at a time, from [`mutation`](super::mutation()). Copy it freely.
pub struct Mutation<I, P: Procedure> {
    running: Signal<bool>,
    reason: Signal<Option<Reason>>,
    call: Signal<Option<Make<I, P>>>,
    context: Signal<Option<Rc<Context>>>,
}

impl<I, P: Procedure> Clone for Mutation<I, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I, P: Procedure> Copy for Mutation<I, P> {}

/// Sends a change through a procedure, one at a time:
///
/// ```
/// # mod api {
/// #     use uxide::rpc;
/// #     #[rpc::root]
/// #     #[derive(Clone)]
/// #     pub struct App;
/// #     #[rpc::mutation]
/// #     pub async fn rename(app: App, id: u32, title: String) -> rpc::Result<String> { Ok(format!("{id} {title}")) }
/// #     rpc::router! { rename }
/// # }
/// use uxide::prelude::*;
/// use uxide::rpc::mutation;
///
/// #[component]
/// fn Rename(id: u32) -> impl IntoView {
///     let title = signal(String::from("Hello"));
///     let rename = mutation(api::rename);
///     ux! {
///         View {
///             Button {
///                 disabled: rename.is_running(),
///                 on_click: move || rename.run((id, title.get())).then(|result| match result {
///                     Ok(title) => alert("Saved", &title),
///                     Err(error) => alert("Not saved", &error),
///                 }),
///                 "Save"
///             }
///             if let Some(error) = rename.error() { Text { color: Color::Danger, "{error}" } }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Rename { id: 7u32 } });
/// # app.click("Save");
/// # app.answer_from(&api::router(api::App));
/// # assert_eq!(app.dialogs(), ["Saved: 7 Hello"]);
/// ```
///
/// `run` takes one argument as it is, several as a tuple, and none as `()`. The change goes on when
/// the screen closes, so that nobody has to guess whether it was sent.
///
/// The [`mutation`](crate::mutation()) of the prelude is another one: it takes any request.
#[track_caller]
pub fn mutation<M, F>(call: F) -> Mutation<F::Input, F::Procedure>
where
    F: Function<M>,
    F::Procedure: Mounted<Kind: kind::IsMutation>,
{
    let call: Make<F::Input, F::Procedure> = Rc::new(move |input| call.call(input));
    Mutation {
        running: signal(false),
        reason: signal(None),
        call: signal(Some(call)),
        context: signal(Some(Rc::new(Context::current()))),
    }
}

impl<I: 'static, P: Mounted<Kind: kind::IsMutation>> Mutation<I, P> {
    /// Whether it is on its way, as a signal: `disabled: save.is_running()`.
    pub fn is_running(&self) -> Signal<bool> {
        self.running
    }

    /// Why the last one did not succeed, until the next one starts. Reactive.
    pub fn error(&self) -> Option<Failed<P::Error>> {
        self.reason.get().map(Reason::failed)
    }

    /// Sends the change. Does nothing while the one before is still on its way.
    pub fn run(&self, input: I) -> Running<P> {
        let then = Rc::new(RefCell::new(None::<Done<P>>));
        let running = Running(then.clone());
        if self.running.get_untracked() {
            return running;
        }
        let Some(call) = self.call.get_untracked() else { return running };
        let (is_running, reason, context) = (self.running, self.reason, self.context.get_untracked());
        crate::batch(|| {
            is_running.set(true);
            reason.set(None);
        });
        call(input).request().send(move |result| {
            let result = read::<P::Output>(result);
            crate::batch(|| {
                is_running.set(false);
                reason.set(result.as_ref().err().cloned());
                let then = then.borrow_mut().take();
                if let (Some(then), Some(context)) = (then, context) {
                    context.run(|| then(result.map_err(Reason::failed)));
                }
            });
        });
        running
    }
}

type Done<P> = Box<dyn FnOnce(std::result::Result<<P as Procedure>::Output, Failed<<P as Procedure>::Error>>)>;

/// A change on its way, from [`Mutation::run`]. It goes on without `then` too.
pub struct Running<P: Procedure>(Rc<RefCell<Option<Done<P>>>>);

impl<P: Procedure> Running<P> {
    /// Runs on the main thread with the answer, or with the reason why there is none.
    pub fn then(self, done: impl FnOnce(std::result::Result<P::Output, Failed<P::Error>>) + 'static) {
        self.0.replace(Some(Box::new(done)));
    }
}
