//! Server data with a cache: fetch once, show it everywhere, keep it fresh.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[derive(Clone, PartialEq, serde::Deserialize)]
//! struct Post { id: u32, title: String }
//!
//! #[component]
//! fn Posts() -> impl IntoView {
//!     let posts = query::<Vec<Post>>("posts", || Request::get("/posts"));
//!     ux! {
//!         View {
//!             match posts.get() {
//!                 Load::Loading => { Spinner {} }
//!                 Load::Failed(error) => { Text { "{error}" } }
//!                 Load::Ready(posts) => { for post in posts { Text { text: post.title } } }
//!             }
//!         }
//!     }
//! }
//! # let _ = Posts;
//! ```
//!
//! - Every `query` with the same key shares one request and one cached answer.
//! - A screen that opens later shows the cached answer at once and refreshes
//!   it in the background, unless it is younger than the query's
//!   [`stale_time`](QueryOptions::stale_time).
//! - [`invalidate`] marks keys as out of date; queries on screen fetch again.
//! - [`set_query_data`] changes the cached answer directly, for showing a
//!   change before the server confirms it; [`query_data`] reads it.
//! - [`QueryOptions`] adds a refresh interval and retries after failures.
//! - [`mutation`] sends changes and reports whether one is in progress.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

use serde::de::DeserializeOwned;

use crate::platform::{Load, Request, after, every, now};
use crate::reactive::{Signal, effect, global_signal, signal};
use crate::rpc::{Function, Mounted, key_of, kind::IsQuery};

/// How a query fetches, kept with a signal that dies with the query's screen.
type User = (Signal<()>, Rc<dyn Fn()>);
/// Turns a mutation's input into the request to send.
type BuildRequest<I> = Rc<dyn Fn(&I) -> Request>;
/// Gets a value and hands it over.
type Source<T> = Rc<dyn Fn(Done<T>)>;
/// With the result, and whether it may be asked again after a failure.
pub(crate) type Done<T> = Box<dyn FnOnce(Result<T, String>, bool)>;

/// What is known about one key.
struct Entry {
    /// The decoded answer, as the type the first query asked for.
    data: Option<Rc<dyn Any>>,
    error: Option<String>,
    /// A request for this key is on its way.
    fetching: bool,
    /// When the data arrived, on the platform's clock; `None` once it has
    /// been invalidated.
    fetched_at: Option<f64>,
    /// Bumped whenever anything above changes; queries subscribe to it.
    version: Signal<u64>,
    /// One per query that uses this key: a signal that dies with the query's
    /// screen, and how that query fetches.
    users: Vec<User>,
}

impl Entry {
    /// How to fetch this key again, if a query for it is still on screen.
    fn refetch(&mut self) -> Option<Rc<dyn Fn()>> {
        self.users.retain(|(on_screen, _)| on_screen.is_alive());
        self.users.first().map(|(_, refetch)| refetch.clone())
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
}

fn with_entry<R>(key: &str, use_entry: impl FnOnce(&mut Entry) -> R) -> R {
    CACHE.with_borrow_mut(|cache| {
        let entry = cache.entry(key.to_string()).or_insert_with(|| Entry {
            data: None,
            error: None,
            fetching: false,
            fetched_at: None,
            version: global_signal(0),
            users: Vec::new(),
        });
        use_entry(entry)
    })
}

fn bump(key: &str) {
    let version = with_entry(key, |entry| entry.version);
    version.update(|version| *version += 1);
}

/// How a query behaves. The defaults match a plain [`query`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct QueryOptions {
    stale_time: u32,
    refetch_every: Option<u32>,
    retries: u32,
}

impl QueryOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// For how many milliseconds a cached answer counts as fresh. A query
    /// that appears while the answer is fresh shows it without fetching.
    /// The default, 0, refreshes every time a query appears.
    pub fn stale_time(mut self, milliseconds: u32) -> Self {
        self.stale_time = milliseconds;
        self
    }

    /// Fetches again every so many milliseconds while the query is on screen.
    pub fn refetch_every(mut self, milliseconds: u32) -> Self {
        self.refetch_every = Some(milliseconds);
        self
    }

    /// How many times to try again after a failure before reporting it,
    /// waiting one second longer before each attempt. The default is 0.
    pub fn retries(mut self, retries: u32) -> Self {
        self.retries = retries;
        self
    }
}

/// Asks the source for `key` unless one is already on its way.
fn fetch<T: 'static>(key: &str, source: Source<T>, retries: u32) {
    if with_entry(key, |entry| std::mem::replace(&mut entry.fetching, true)) {
        return;
    }
    bump(key);
    attempt(key.to_string(), source, retries, 1);
}

/// One try at fetching `key`; on failure, another after a growing pause
/// while tries are left.
fn attempt<T: 'static>(key: String, source: Source<T>, left: u32, number: u32) {
    let ask = source.clone();
    ask(Box::new(move |result, can_repeat| {
        if result.is_err() && can_repeat && left > 0 {
            after(1000 * number, move || attempt(key, source, left - 1, number + 1));
            return;
        }
        let arrived = now();
        with_entry(&key, |entry| {
            entry.fetching = false;
            match result {
                Ok(value) => {
                    entry.data = Some(Rc::new(value));
                    entry.error = None;
                    entry.fetched_at = Some(arrived);
                }
                Err(error) => entry.error = Some(error),
            }
        });
        bump(&key);
    }));
}

/// Replaces the cached answer for `key` and updates every query showing it,
/// without asking the server: for showing a change before it is confirmed.
/// Follow it with the real request and [`invalidate`] to settle the truth.
pub fn set_query_data<T: 'static>(key: &str, value: T) {
    let arrived = now();
    with_entry(key, |entry| {
        entry.data = Some(Rc::new(value));
        entry.error = None;
        entry.fetched_at = Some(arrived);
    });
    bump(key);
}

/// The cached answer for `key`, if there is one of type `T`.
pub fn query_data<T: Clone + 'static>(key: &str) -> Option<T> {
    with_entry(key, |entry| entry.data.as_ref().and_then(|data| data.downcast_ref::<T>()).cloned())
}

/// Cached server data for one key. Copy it freely.
pub struct Query<T> {
    key: Signal<String>,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Query<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Query<T> {}

impl<T: Clone + 'static> Query<T> {
    /// The data, or why there is none yet. Cached data stays `Ready` while
    /// it is being refreshed; an error shows only when nothing is cached.
    pub fn get(&self) -> Load<T> {
        let key = self.key.get();
        let version = with_entry(&key, |entry| entry.version);
        version.get(); // subscribe
        with_entry(&key, |entry| {
            let cached = entry.data.as_ref().and_then(|data| data.downcast_ref::<T>());
            match (cached, &entry.error) {
                (Some(value), _) => Load::Ready(value.clone()),
                (None, Some(error)) if !entry.fetching => Load::Failed(error.clone()),
                _ => Load::Loading,
            }
        })
    }

    /// Whether a request is on its way, including a background refresh.
    pub fn fetching(&self) -> bool {
        let key = self.key.get();
        let version = with_entry(&key, |entry| entry.version);
        version.get();
        with_entry(&key, |entry| entry.fetching)
    }

    /// Fetches again now.
    pub fn refetch(&self) {
        self.refetch_now();
    }
}

impl<T> Query<T> {
    fn refetch_now(&self) {
        let refetch = with_entry(&self.key.get_untracked(), Entry::refetch);
        if let Some(refetch) = refetch {
            refetch();
        }
    }
}

/// Fetches `request()` and caches the decoded answer under `key`.
#[track_caller]
pub fn query<T: DeserializeOwned + 'static>(
    key: impl Into<String>,
    request: impl Fn() -> Request + 'static,
) -> Query<T> {
    let key = key.into();
    query_with(move || key.clone(), QueryOptions::default(), request)
}

/// Like [`query`], with [`QueryOptions`]: a stale time, a refresh interval,
/// retries.
#[track_caller]
pub fn query_options<T: DeserializeOwned + 'static>(
    key: impl Into<String>,
    options: QueryOptions,
    request: impl Fn() -> Request + 'static,
) -> Query<T> {
    let key = key.into();
    query_with(move || key.clone(), options, request)
}

/// Like [`query_options`], with a key computed from signals: when it changes,
/// the query switches to the other key's data, fetching it if needed.
#[track_caller]
pub fn query_with<T: DeserializeOwned + 'static>(
    key: impl Fn() -> String + 'static,
    options: QueryOptions,
    request: impl Fn() -> Request + 'static,
) -> Query<T> {
    start(key, options, Rc::new(move |done| request().send_json(|result| done(result, true))))
}

/// Like [`query_with`], with async code in place of a single request: several
/// requests, a database, or a computation in the [`background`](crate::background).
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Total() -> impl IntoView {
///     let total = query_async(|| "total".to_string(), QueryOptions::new(), async || {
///         let paid = Request::get("https://example.com/paid").fetch::<u32>();
///         let open = Request::get("https://example.com/open").fetch::<u32>();
///         Ok(paid.await? + open.await?)
///     });
///     ux! {
///         Text {
///             text: move || match total.get() {
///                 Load::Ready(total) => total.to_string(),
///                 Load::Failed(error) => error,
///                 Load::Loading => "…".to_string(),
///             }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(Total);
/// app.respond("https://example.com/open", Ok((200, "2")));
/// app.respond("https://example.com/paid", Ok((200, "40")));
/// assert_eq!(app.texts(), ["42"]);
/// ```
#[track_caller]
pub fn query_async<T: 'static>(
    key: impl Fn() -> String + 'static,
    options: QueryOptions,
    load: impl AsyncFn() -> Result<T, String> + 'static,
) -> Query<T> {
    let load = Rc::new(load);
    let source = move |done: Done<T>| {
        // Says so if the code ends without a result, after a panic.
        let mut done = Unless(Some(done));
        let load = load.clone();
        // No screen owns it: others may wait for the same key.
        crate::tasks::start(async move {
            let result = load().await;
            if let Some(done) = done.0.take() {
                done(result, true);
            }
        });
    };
    start(key, options, Rc::new(source))
}

/// For [`rpc::query`](crate::rpc::query()), which reads answers in its own way.
#[track_caller]
pub(crate) fn query_from<T: 'static>(
    key: impl Fn() -> String + 'static,
    options: QueryOptions,
    source: impl Fn(Done<T>) + 'static,
) -> Query<T> {
    start(key, options, Rc::new(source))
}

/// Reports an error when it is dropped with the callback still in it.
struct Unless<T: 'static>(Option<Done<T>>);

impl<T: 'static> Drop for Unless<T> {
    fn drop(&mut self) {
        if let Some(done) = self.0.take()
            && crate::platform::try_platform().is_some()
        {
            after(0, move || done(Err("Loading ended without a result".to_string()), true));
        }
    }
}

#[track_caller]
fn start<T: 'static>(key: impl Fn() -> String + 'static, options: QueryOptions, source: Source<T>) -> Query<T> {
    let current = signal(String::new());
    // Dies with the screen, which is how the cache knows this query is gone.
    let on_screen = signal(());
    effect(move || {
        let key = key();
        let refetch: Rc<dyn Fn()> = {
            let (key, source) = (key.clone(), source.clone());
            Rc::new(move || fetch(&key, source.clone(), options.retries))
        };
        let fresh = with_entry(&key, |entry| {
            entry.users.push((on_screen, refetch.clone()));
            let age = entry.fetched_at.map(|fetched_at| now() - fetched_at);
            entry.data.is_some() && age.is_some_and(|age| age < f64::from(options.stale_time))
        });
        current.set(key);
        if !fresh {
            refetch();
        }
    });
    let query = Query { key: current, marker: PhantomData };
    if let Some(interval) = options.refetch_every {
        every(interval, move || query.refetch_now());
    }
    query
}

/// Marks cached answers as out of date: every key that starts with a text, `invalidate("posts")`, or
/// every answer of a [procedure](crate::rpc), `invalidate(api::posts::list)`, whatever its input was.
/// Queries that are on screen fetch again; the others will when they are next shown.
pub fn invalidate<M>(what: impl Stale<M>) {
    let prefix = what.prefix();
    make_stale(&prefix);
    crate::patches::inside::tell(|| crate::patches::inside::News::Stale(prefix));
}

/// What [`invalidate`] takes. `M` only keeps the two apart; the compiler finds it by itself.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is neither a key nor a procedure",
    label = "expected a text, or a function with `#[rpc::query]` like `api::todos::list`"
)]
pub trait Stale<M> {
    #[doc(hidden)]
    fn prefix(self) -> String;
}

/// Tells a key from a procedure.
#[doc(hidden)]
pub enum Key {}

impl<T: AsRef<str> + ?Sized> Stale<Key> for &T {
    fn prefix(self) -> String {
        self.as_ref().to_string()
    }
}

impl<M, F> Stale<(M,)> for F
where
    F: Function<M>,
    F::Procedure: Mounted<Kind: IsQuery>,
{
    fn prefix(self) -> String {
        key_of::<F::Procedure>()
    }
}

pub(crate) fn make_stale(prefix: &str) {
    let refetches: Vec<_> = CACHE.with_borrow_mut(|cache| {
        cache
            .iter_mut()
            .filter(|(key, _)| key.starts_with(prefix))
            .filter_map(|(_, entry)| {
                // No longer fresh, whatever its stale time says.
                entry.fetched_at = None;
                entry.refetch()
            })
            .collect()
    });
    for refetch in refetches {
        refetch();
    }
}

/// Drops the whole cache when new code is loaded into the running app.
///
/// The cached answers are values of the app's own types, and the new code
/// may give those types another shape; reading an old value as the new type
/// would be reading garbage. The queries of the new code fetch again.
pub(crate) fn forget_for_new_code() {
    let old = CACHE.with_borrow_mut(std::mem::take);
    drop(old);
}

/// Forgets everything cached, also pictures, for example after signing out.
pub fn clear_cache() {
    crate::platform::platform().forget_pictures();
    clear();
    crate::patches::inside::tell(|| crate::patches::inside::News::Cleared);
}

pub(crate) fn clear() {
    let versions: Vec<_> = CACHE.with_borrow_mut(|cache| {
        cache
            .values_mut()
            .map(|entry| {
                entry.data = None;
                entry.error = None;
                entry.version
            })
            .collect()
    });
    for version in versions {
        version.update(|version| *version += 1);
    }
}

/// A change sent to the server. Copy it freely.
pub struct Mutation<I> {
    pending: Signal<bool>,
    error: Signal<Option<String>>,
    request: Signal<Option<BuildRequest<I>>>,
}

impl<I> Clone for Mutation<I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I> Copy for Mutation<I> {}

impl<I: 'static> Mutation<I> {
    /// Whether a request is on its way; use it to disable the button.
    pub fn pending(&self) -> bool {
        self.pending.get()
    }

    /// The last error, cleared when the next request starts.
    pub fn error(&self) -> Option<String> {
        self.error.get()
    }

    /// Sends the change. Ignored while a previous one is still on its way.
    pub fn run(&self, input: I) {
        self.run_then::<serde::de::IgnoredAny>(input, |_| {});
    }

    /// Sends the change and calls `done` with the decoded answer on success.
    pub fn run_then<R: DeserializeOwned + 'static>(&self, input: I, done: impl FnOnce(R) + 'static) {
        if self.pending.get_untracked() {
            return;
        }
        let Some(build) = self.request.get_untracked() else {
            return;
        };
        let (pending, error) = (self.pending, self.error);
        pending.set(true);
        error.set(None);
        build(&input).send_json::<R>(move |result| {
            pending.set(false);
            match result {
                Ok(answer) => done(answer),
                Err(message) => error.set(Some(message)),
            }
        });
    }
}

type Perform<I, T> = Rc<dyn Fn(I) -> std::pin::Pin<Box<dyn Future<Output = Result<T, String>>>>>;

/// Work that changes something, one at a time, from [`mutation_async`]. Copy it freely.
pub struct AsyncMutation<I, T = ()> {
    pending: Signal<bool>,
    error: Signal<Option<String>>,
    work: Signal<Option<Perform<I, T>>>,
}

impl<I, T> Clone for AsyncMutation<I, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I, T> Copy for AsyncMutation<I, T> {}

impl<I: 'static, T: 'static> AsyncMutation<I, T> {
    /// Whether it is at work; use it to disable the button.
    pub fn pending(&self) -> bool {
        self.pending.get()
    }

    /// The last error, cleared when it starts again.
    pub fn error(&self) -> Option<String> {
        self.error.get()
    }

    /// Starts the work. Ignored while it is still at the one before.
    pub fn run(&self, input: I) {
        self.run_then(input, |_| {});
    }

    /// Starts the work and calls `done` with what it gives, unless that is an error.
    pub fn run_then(&self, input: I, done: impl FnOnce(T) + 'static) {
        /// Also after a panic, or the button would stay off for ever.
        struct AtWork(Signal<bool>);
        impl Drop for AtWork {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        if self.pending.get_untracked() {
            return;
        }
        let Some(work) = self.work.get_untracked() else {
            return;
        };
        let (pending, error) = (self.pending, self.error);
        crate::batch(|| {
            pending.set(true);
            error.set(None);
        });
        // No screen owns it: half of it done is worse than a screen that is gone.
        crate::tasks::start(async move {
            let at_work = AtWork(pending);
            let result = work(input).await;
            crate::batch(|| {
                drop(at_work);
                match result {
                    Ok(answer) => done(answer),
                    Err(reason) => error.set(Some(reason)),
                }
            });
        });
    }
}

/// Work with several steps that changes something, such as signing in: it runs one at a time, and
/// says whether it is at work and why it did not succeed.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn SignIn() -> impl IntoView {
///     let (name, password) = (signal(String::new()), signal(String::new()));
///     let sign_in = mutation_async(async |(name, password): (String, String)| {
///         let token: String = Request::post("/login").json(&(name, password)).fetch().await?;
///         storage::set("token", &token);
///         Ok(())
///     });
///     ux! {
///         View {
///             TextInput { value: name, placeholder: "Name" }
///             TextInput { value: password, placeholder: "Password", secure: true }
///             if let Some(error) = sign_in.error() { Text { color: Color::Danger, "{error}" } }
///             Button {
///                 on_click: move || sign_in.run((name.get(), password.get())),
///                 disabled: move || sign_in.pending(),
///                 "Sign in"
///             }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(SignIn);
/// app.click("Sign in");
/// assert!(!app.click("Sign in"), "it is off while it works");
/// app.respond("/login", Ok((401, "")));
/// assert_eq!(app.texts(), ["The server answered 401"]);
/// app.click("Sign in");
/// app.respond("/login", Ok((200, r#""a token""#)));
/// assert_eq!(storage::get("token").as_deref(), Some("a token"));
/// assert!(app.texts().is_empty());
/// ```
///
/// It goes on when the screen closes, so that nothing is left half done. For a single
/// procedure of your own server there is [`rpc::mutation`](crate::rpc::mutation()).
#[track_caller]
pub fn mutation_async<I: 'static, T: 'static>(
    work: impl AsyncFn(I) -> Result<T, String> + 'static,
) -> AsyncMutation<I, T> {
    let work = Rc::new(work);
    let work: Perform<I, T> = Rc::new(move |input| {
        let work = work.clone();
        Box::pin(async move { work(input).await })
    });
    AsyncMutation { pending: signal(false), error: signal(None), work: signal(Some(work)) }
}

/// Describes a change: `request` turns the input into the request to send.
#[track_caller]
pub fn mutation<I: 'static>(request: impl Fn(&I) -> Request + 'static) -> Mutation<I> {
    let request: BuildRequest<I> = Rc::new(request);
    Mutation { pending: signal(false), error: signal(None), request: signal(Some(request)) }
}
