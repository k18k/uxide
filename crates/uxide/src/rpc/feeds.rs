//! What a subscription sends, and how it goes on after a lost connection.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write;
use std::future::Future;
use std::hash::BuildHasher;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use serde::Serialize;

use super::alarm::Alarm;
use super::error::Refusal;
use super::service::report;

/// Messages for everybody who listens. Keep one for as long as the server runs, and
/// return its [`feed`](Topic::feed) from a subscription.
///
/// It remembers the last messages. An app that has lost its connection gets those it
/// has missed. If they are too many, or the server was started again, the app is told
/// to load everything anew: see `on_start` of [`subscription`](super::subscription()).
///
/// ```
/// mod api {
///     use uxide::rpc;
///
///     #[rpc::root]
///     #[derive(Clone)]
///     pub struct App { pub lines: rpc::Topic<String> }
///
///     #[rpc::subscription]
///     pub async fn news(app: App) -> rpc::Result<rpc::Feed<String>> {
///         Ok(app.lines.feed())
///     }
///
///     rpc::router! { news }
/// }
/// use uxide::prelude::*;
/// use uxide::rpc::{Topic, subscription};
///
/// #[component]
/// fn News() -> impl IntoView {
///     let all = signal(Vec::<String>::new());
///     subscription(api::news, move |line| all.update(|all| all.push(line)));
///     ux! { View { for line in all.get() { Text { "{line}" } } } }
/// }
///
/// let lines = Topic::new();
/// let server = api::router(api::App { lines: lines.clone() });
/// let app = uxide::headless::Headless::mount(News);
/// app.answer_from(&server);
/// lines.send("It rains".to_string());
/// app.answer_from(&server);
/// assert_eq!(app.texts(), ["It rains"]);
/// ```
pub struct Topic<T>(Arc<Mutex<Kept<T>>>);

impl<T> Clone for Topic<T> {
    fn clone(&self) -> Self {
        Topic(self.0.clone())
    }
}

struct Kept<T> {
    /// Tells the numbers of this topic from those of another, or of an earlier start.
    name: u64,
    /// How many there have been.
    count: u64,
    last: VecDeque<Arc<(T, String)>>,
    most: usize,
    listening: HashMap<u64, Waker>,
    listeners: u64,
}

fn lock<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Serialize + Send + Sync + 'static> Default for Topic<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Serialize + Send + Sync + 'static> Topic<T> {
    /// Remembers the last 256 messages.
    pub fn new() -> Self {
        Self::keeping(256)
    }

    /// Remembers this many messages. They stay in memory.
    pub fn keeping(most: usize) -> Self {
        // Random by itself, with keys from the system.
        let name = RandomState::new().hash_one(0);
        let kept =
            Kept { name, count: 0, last: VecDeque::new(), most: most.max(1), listening: HashMap::new(), listeners: 0 };
        Topic(Arc::new(Mutex::new(kept)))
    }

    /// Sends a message to everybody who listens. Never waits: who is too slow for all
    /// of them is told to load everything anew.
    pub fn send(&self, message: T) {
        let text = match serde_json::to_string(&message) {
            Ok(text) => text,
            Err(error) => return report(&format!("a message of a topic cannot be sent: {error}")),
        };
        let listening = {
            let mut kept = lock(&self.0);
            kept.count += 1;
            kept.last.push_back(Arc::new((message, text)));
            if kept.last.len() > kept.most {
                kept.last.pop_front();
            }
            std::mem::take(&mut kept.listening)
        };
        for waker in listening.into_values() {
            waker.wake();
        }
    }

    /// Everything from now on, or from where the app has stopped.
    pub fn feed(&self) -> Feed<T> {
        self.feed_of(|_| true)
    }

    /// Like [`feed`](Topic::feed), only with the messages that this person may see:
    /// `topic.feed_of(move |post| post.owner == session.user)`.
    pub fn feed_of(&self, fits: impl Fn(&T) -> bool + Send + 'static) -> Feed<T> {
        let topic = self.0.clone();
        let open = move |after: Option<String>| -> Box<dyn Follow> {
            let mut kept = lock(&topic);
            kept.listeners += 1;
            let (id, name, count) = (kept.listeners, kept.name, kept.count);
            drop(kept);
            let seen = after.and_then(|after| number(&after, name)).filter(|seen| *seen <= count);
            let follower =
                Follower { topic, fits: Box::new(fits), id, at: seen.unwrap_or(count), is_new: seen.is_none() };
            Box::new(follower)
        };
        Feed { open: Box::new(open), message: std::marker::PhantomData }
    }
}

/// The number of a message, if it is one of the topic `name`.
fn number(id: &str, name: u64) -> Option<u64> {
    let (own, number) = id.split_once('-')?;
    (own == format!("{name:x}")).then(|| number.parse().ok())?
}

/// What a subscription returns, from [`Topic::feed`].
#[must_use = "return it from a procedure with `#[rpc::subscription]`"]
pub struct Feed<T> {
    pub(crate) open: Box<dyn FnOnce(Option<String>) -> Box<dyn Follow> + Send>,
    message: std::marker::PhantomData<fn() -> T>,
}

/// Something to tell the app.
#[doc(hidden)]
pub enum Told {
    /// It cannot go on where it was, or has only begun.
    Start(String),
    Message(String, Arc<dyn AsText>),
}

#[doc(hidden)]
pub trait AsText: Send + Sync {
    fn text(&self) -> &str;
}

impl<T: Send + Sync> AsText for (T, String) {
    fn text(&self) -> &str {
        &self.1
    }
}

#[doc(hidden)]
pub trait Follow: Send {
    fn next(&mut self, context: &mut Context<'_>) -> Poll<Told>;
    /// Up to where it has looked, also at messages that are not for this person.
    fn at(&self) -> String;
}

struct Follower<T> {
    topic: Arc<Mutex<Kept<T>>>,
    fits: Box<dyn Fn(&T) -> bool + Send>,
    id: u64,
    /// How many messages it has seen or left out.
    at: u64,
    is_new: bool,
}

impl<T: Send + Sync + 'static> Follow for Follower<T> {
    fn next(&mut self, context: &mut Context<'_>) -> Poll<Told> {
        loop {
            let message = {
                let mut kept = lock(&self.topic);
                let oldest = kept.count - kept.last.len() as u64;
                if self.is_new || self.at < oldest {
                    self.is_new = false;
                    self.at = kept.count;
                    return Poll::Ready(Told::Start(format!("{:x}-{}", kept.name, self.at)));
                }
                if self.at == kept.count {
                    kept.listening.insert(self.id, context.waker().clone());
                    return Poll::Pending;
                }
                kept.last[(self.at - oldest) as usize].clone()
            };
            self.at += 1;
            // Not under the lock: it is the code of the app.
            if (self.fits)(&message.0) {
                return Poll::Ready(Told::Message(self.at(), message));
            }
        }
    }

    fn at(&self) -> String {
        format!("{:x}-{}", lock(&self.topic).name, self.at)
    }
}

impl<T> Drop for Follower<T> {
    fn drop(&mut self) {
        let _waker = lock(&self.topic).listening.remove(&self.id);
    }
}

/// How often a silent stream says that it is still there.
const HEARTBEAT: Duration = Duration::from_secs(15);

/// The body of a stream, part by part, from [`Service::reply`](super::Service::reply).
pub struct Chunks {
    follow: Box<dyn Follow>,
    heartbeat: Alarm,
    until: Alarm,
    is_silent: bool,
    is_over: bool,
    _permit: Permit,
}

impl Chunks {
    pub(crate) fn new(follow: Box<dyn Follow>, permit: Permit, time: Duration) -> Self {
        Chunks {
            follow,
            heartbeat: Alarm::after(HEARTBEAT),
            until: Alarm::after(time),
            is_silent: true,
            is_over: false,
            _permit: permit,
        }
    }

    /// The next part, or `None` at the end.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        std::future::poll_fn(|context| self.poll_next(context)).await
    }

    /// Like [`next`](Chunks::next), for a `Stream` of the crate `futures` or a body of
    /// your web framework.
    pub fn poll_next(&mut self, context: &mut Context<'_>) -> Poll<Option<Vec<u8>>> {
        if self.is_over || Pin::new(&mut self.until).poll(context).is_ready() {
            self.is_over = true;
            return Poll::Ready(None);
        }
        // All that is there goes out together, but no more at once than fits a packet or two.
        let mut text = String::new();
        while text.len() < 16 * 1024 {
            let Poll::Ready(told) = self.follow.next(context) else { break };
            // JSON has no line breaks of its own.
            let _ = match told {
                Told::Start(id) => write!(text, "event: start\nid: {id}\ndata: \n\n"),
                Told::Message(id, message) => write!(text, "id: {id}\ndata: {}\n\n", message.text()),
            };
        }
        // Something goes out at once, since many servers send the headers only then.
        if text.is_empty() && (self.is_silent || Pin::new(&mut self.heartbeat).poll(context).is_ready()) {
            let _ = write!(text, "id: {}\n\n", self.follow.at());
        }
        if text.is_empty() {
            return Poll::Pending;
        }
        self.is_silent = false;
        self.heartbeat = Alarm::after(HEARTBEAT);
        Poll::Ready(Some(text.into_bytes()))
    }
}

/// How many streams are open.
pub(crate) struct Open {
    of_one: usize,
    of_all: usize,
    /// All together, and by the hash of who has opened them.
    now: Mutex<(usize, HashMap<u64, usize>)>,
    hasher: RandomState,
}

impl Open {
    pub(crate) fn new(of_one: usize, of_all: usize) -> Self {
        Open { of_one, of_all, now: Mutex::default(), hasher: RandomState::new() }
    }
}

/// The place of one open stream.
pub(crate) struct Permit {
    open: Arc<Open>,
    who: Option<u64>,
}

impl Permit {
    pub(crate) fn take(open: &Arc<Open>, who: Option<&str>) -> Result<Permit, Refusal> {
        let who = who.map(|who| open.hasher.hash_one(who));
        let mut now = lock(&open.now);
        if now.0 >= open.of_all {
            return Err(Refusal::new(503, "The server has too many streams open"));
        }
        if let Some(who) = who {
            let own = now.1.entry(who).or_default();
            if *own >= open.of_one {
                return Err(Refusal::new(429, "Too many streams are open"));
            }
            *own += 1;
        }
        now.0 += 1;
        Ok(Permit { open: open.clone(), who })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut now = lock(&self.open.now);
        now.0 -= 1;
        if let Some(who) = self.who
            && let Some(own) = now.1.get_mut(&who)
        {
            *own -= 1;
            if *own == 0 {
                now.1.remove(&who);
            }
        }
    }
}
