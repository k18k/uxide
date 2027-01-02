//! Async code: `spawn`, and what can be awaited in it.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Save(name: Signal<String>) -> impl IntoView {
//!     let status = signal(String::new());
//!     ux! {
//!         View {
//!             Button {
//!                 on_click: async move || {
//!                     status.set("Saving".to_string());
//!                     match Request::post("https://example.com/names").json(&name.get()).await {
//!                         Ok(_) => status.set("Saved".to_string()),
//!                         Err(error) => status.set(error),
//!                     }
//!                 },
//!                 "Save"
//!             }
//!             Text { "{status}" }
//!         }
//!     }
//! }
//!
//! let app = uxide::headless::Headless::mount(|| ux! { Save { name: signal("Ada".to_string()) } });
//! app.click("Save");
//! assert_eq!(app.texts(), ["Saving"]);
//! app.respond("https://example.com/names", Ok((200, "")));
//! assert_eq!(app.texts(), ["Saved"]);
//! ```
//!
//! Everything runs on the thread of the user interface, between two events,
//! so signals can be used as anywhere else. There is no runtime to start:
//! timers, requests and native calls wake the code that waits for them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::mem::ManuallyDrop;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context as Polling, Poll, Wake, Waker};
use std::thread::ThreadId;

use crate::context::Context;
use crate::module::Call;
use crate::platform::{Dialog, Request, Response, after, guard, take_panic_message, try_platform};
use crate::reactive::{self, Scope, untrack};
use crate::targets::WorksHere;

type Work = Pin<Box<dyn Future<Output = ()>>>;

struct Task {
    /// Taken out while it runs.
    work: Option<Work>,
    context: Context,
    /// The handler that has started it, for the inspector.
    cause: Option<(&'static str, &'static std::panic::Location<'static>)>,
    /// What it creates, if it belongs to a screen. The screen holds it, so it goes away with it.
    made: Option<Weak<RefCell<Scope>>>,
}

type Job = Box<dyn FnOnce() + Send>;

/// What the main thread has to do next. Any thread may add to it.
struct Queue {
    woken: Mutex<Vec<u64>>,
    jobs: Mutex<VecDeque<Job>>,
    /// Whether another thread has called and nobody has looked yet.
    called: AtomicBool,
    home: ThreadId,
}

thread_local! {
    // What a thread still has when it ends stays as it is. Only the thread of a test ends, and what an app
    // holds may need others of these, or its own runtime, to be dropped: by then some are gone.
    static TASKS: RefCell<ManuallyDrop<HashMap<u64, Task>>> = RefCell::default();
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    static QUEUE: ManuallyDrop<Arc<Queue>> =
        ManuallyDrop::new(Arc::new(Queue {
            woken: Mutex::default(),
            jobs: Mutex::default(),
            called: AtomicBool::new(false),
            home: std::thread::current().id(),
        }));
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// Set by a future that will never have a value.
    static ENDED: Cell<bool> = const { Cell::new(false) };
    /// What waits for values that nobody will send any more.
    static LET_DOWN: RefCell<ManuallyDrop<Vec<Waker>>> = RefCell::default();
}

fn queue() -> Arc<Queue> {
    QUEUE.with(|queue| Arc::clone(queue))
}

/// How another thread makes the main thread call [`run_ready`].
static CALL_HOME: OnceLock<fn()> = OnceLock::new();

/// For backends with threads: `call` runs on any thread, and lets the main
/// thread call [`run_ready`].
pub fn set_call_home(call: fn()) {
    let _ = CALL_HOME.set(call);
}

struct TaskWaker {
    id: u64,
    queue: Arc<Queue>,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.queue.woken.lock().unwrap_or_else(PoisonError::into_inner).push(self.id);
        self.queue.call_home();
    }
}

impl Queue {
    fn call_home(&self) {
        if std::thread::current().id() == self.home {
            run_ready();
        } else if let Some(call) = CALL_HOME.get()
            // One call is enough for all that comes until somebody looks.
            && !self.called.swap(true, Ordering::AcqRel)
        {
            call();
        }
    }
}

/// The way back to the main thread, where the signals are. Get it there with
/// [`main_thread`], and take it to any thread.
#[derive(Clone)]
pub struct MainThread(Arc<Queue>);

impl MainThread {
    /// Runs `work` on the main thread as soon as it is free. Works in the
    /// order in which it is called. A thread that calls it all the time does not
    /// hold up the screen: what does not fit into a frame waits for the next one.
    pub fn run(&self, work: impl FnOnce() + Send + 'static) {
        self.0.jobs.lock().unwrap_or_else(PoisonError::into_inner).push_back(Box::new(work));
        self.0.call_home();
    }
}

/// For code that runs elsewhere, such as an SDK with threads of its own:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Rooms() -> impl IntoView {
///     let rooms = signal(Vec::<String>::new());
///     let ui = main_thread();
///     std::thread::spawn(move || {
///         let loaded = vec!["General".to_string()];
///         ui.run(move || rooms.set(loaded));
///     });
///     ux! { View { for room in rooms.get() { Text { "{room}" } } } }
/// }
/// # let app = uxide::headless::Headless::mount(Rooms);
/// # while app.texts().is_empty() { std::thread::yield_now(); app.advance(1); }
/// # assert_eq!(app.texts(), ["General"]);
/// ```
///
/// In a test, [`Headless::advance`](crate::headless::Headless::advance) runs
/// what has arrived.
pub fn main_thread() -> MainThread {
    MainThread(queue())
}

/// What another async runtime, such as tokio, does for this app. Without one
/// nothing is missing: Uxide runs async code itself.
///
/// Code started with [`spawn`] always runs on the main thread, because signals
/// live there. A runtime of your own adds its timers, its networking and its
/// threads to it:
///
/// ```ignore
/// struct Tokio(tokio::runtime::Runtime);
///
/// impl uxide::Runtime for Tokio {
///     fn enter(&self, run: &mut dyn FnMut()) {
///         let _inside = self.0.enter();
///         run();
///     }
///
///     fn background(&self, work: Box<dyn FnOnce() + Send>) {
///         self.0.spawn_blocking(work);
///     }
/// }
///
/// #[uxide::main(ios, android, web)]
/// fn main() {
///     uxide::set_runtime(Tokio(tokio::runtime::Runtime::new().unwrap()));
///     uxide::launch(App);
/// }
/// ```
pub trait Runtime {
    /// Calls `run`, which goes on with a task, where the runtime's own futures
    /// work.
    fn enter(&self, run: &mut dyn FnMut()) {
        run();
    }

    /// Does the work of [`background`] away from the main thread. Not used in
    /// a browser and in tests, where it is done at once.
    fn background(&self, work: Box<dyn FnOnce() + Send>) {
        if cfg!(not(target_arch = "wasm32")) {
            pool::run(work);
        }
    }
}

/// Uxide's own.
struct Plain;

impl Runtime for Plain {}

/// The threads for work in the background. As many as the device has cores, so
/// a hundred computations do not get a hundred threads.
mod pool {
    use std::collections::VecDeque;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{Condvar, Mutex, PoisonError};
    use std::time::Duration;

    use super::Job;

    struct State {
        jobs: VecDeque<Job>,
        threads: usize,
        idle: usize,
    }

    static STATE: Mutex<State> = Mutex::new(State { jobs: VecDeque::new(), threads: 0, idle: 0 });
    static NEWS: Condvar = Condvar::new();

    pub fn run(job: Job) {
        // Some of the work waits for a file or for another thread.
        let most = std::thread::available_parallelism().map_or(4, |cores| cores.get().max(4));
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.jobs.push_back(job);
        if state.idle < state.jobs.len() && state.threads < most {
            state.threads += 1;
            std::thread::spawn(work);
        } else {
            NEWS.notify_one();
        }
    }

    fn work() {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(job) = state.jobs.pop_front() {
                drop(state);
                // The work reports a panic itself; the thread goes on.
                let _ = catch_unwind(AssertUnwindSafe(job));
                state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            state.idle += 1;
            let (woken, wait) =
                NEWS.wait_timeout(state, Duration::from_secs(10)).unwrap_or_else(PoisonError::into_inner);
            state = woken;
            state.idle -= 1;
            if wait.timed_out() && state.jobs.is_empty() {
                state.threads -= 1;
                return;
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::collections::HashSet;
        use std::sync::mpsc;

        #[test]
        fn many_computations_share_a_few_threads() {
            let (send, receive) = mpsc::channel();
            for number in 0..200 {
                let send = send.clone();
                super::run(Box::new(move || send.send((number, std::thread::current().id())).unwrap()));
            }
            drop(send);
            let done: Vec<_> = receive.iter().collect();
            let most = std::thread::available_parallelism().map_or(4, |cores| cores.get().max(4));
            assert_eq!(done.iter().map(|(number, _)| number).collect::<HashSet<_>>().len(), 200);
            assert!(done.iter().map(|(_, thread)| thread).collect::<HashSet<_>>().len() <= most);
        }

        #[test]
        fn a_thread_survives_work_that_panics() {
            super::run(Box::new(|| std::panic::resume_unwind(Box::new(()))));
            let (send, receive) = mpsc::channel();
            super::run(Box::new(move || send.send(()).unwrap()));
            receive.recv().unwrap();
        }
    }
}

/// Does `work` on another thread, where there are some.
pub(crate) fn elsewhere(work: Box<dyn FnOnce() + Send>) {
    runtime().background(work);
}

thread_local! {
    static RUNTIME: RefCell<ManuallyDrop<Rc<dyn Runtime>>> = RefCell::new(ManuallyDrop::new(Rc::new(Plain)));
}

fn runtime() -> Rc<dyn Runtime> {
    RUNTIME.with_borrow(|runtime| Rc::clone(runtime))
}

/// Lets async code use another runtime too. Call it before [`launch`](crate::launch).
pub fn set_runtime(runtime: impl Runtime + 'static) {
    let _old = RUNTIME.with_borrow_mut(|current| std::mem::replace(&mut **current, Rc::new(runtime)));
}

/// Goes on with every task that was woken. Does nothing when called by one.
pub fn run_ready() {
    /// Rounds before the screen gets its turn, for tasks that wake themselves.
    const ROUNDS: usize = 100;
    /// Milliseconds before the screen gets its turn, for threads that never stop
    /// sending. Half of a frame, or a frame of a fast screen.
    const TURN: u128 = 8;
    let started =
        cfg!(any(target_os = "ios", target_os = "android", uxide_gtk, uxide_windows)).then(std::time::Instant::now);
    let is_late = || started.is_some_and(|started| started.elapsed().as_millis() >= TURN);
    if RUNNING.replace(true) {
        return;
    }
    let queue = queue();
    let take = || std::mem::take(&mut *queue.woken.lock().unwrap_or_else(PoisonError::into_inner));
    for _ in 0..ROUNDS {
        // Before looking: whoever adds something from now on calls again.
        queue.called.store(false, Ordering::Release);
        let mut jobs = std::mem::take(&mut *queue.jobs.lock().unwrap_or_else(PoisonError::into_inner));
        let woken = take();
        if woken.is_empty() && jobs.is_empty() {
            break;
        }
        while !is_late()
            && let Some(job) = jobs.pop_front()
        {
            guard(job);
        }
        woken.into_iter().for_each(go_on);
        if !jobs.is_empty() {
            let mut all = queue.jobs.lock().unwrap_or_else(PoisonError::into_inner);
            jobs.append(&mut all);
            *all = jobs;
        }
        if is_late() {
            break;
        }
    }
    RUNNING.set(false);
    let has_more = !queue.woken.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
        || !queue.jobs.lock().unwrap_or_else(PoisonError::into_inner).is_empty();
    if has_more && let Some(platform) = try_platform() {
        platform.timeout(1, Box::new(run_ready));
    }
}

/// Runs something where the futures of the app's runtime work. What is dropped belongs in here too: the
/// `Drop` of a type may start a task of that runtime.
pub(crate) fn inside<R>(run: impl FnOnce() -> R) -> R {
    let runtime = runtime();
    let (mut run, mut result) = (Some(run), None);
    runtime.enter(&mut || {
        if let Some(run) = run.take() {
            result = Some(run());
        }
    });
    // A runtime that has not called it: better outside of it than not at all.
    result.unwrap_or_else(|| run.take().expect("it has run or it is still there")())
}

fn go_on(id: u64) {
    let work = TASKS.with_borrow_mut(|tasks| {
        let task = tasks.get_mut(&id)?;
        Some((task.work.take()?, task.context.clone(), task.cause, task.made.clone()))
    });
    let Some((mut work, context, cause, made)) = work else {
        return; // Done or stopped.
    };
    let waker = Waker::from(Arc::new(TaskWaker { id, queue: queue() }));
    let _cause = crate::inspect::because_of(cause);
    let mut waits = false;
    ENDED.set(false);
    // A panic shows its message and ends the task.
    guard(|| {
        let mut polling = Polling::from_waker(&waker);
        // Taken out first: the task may set another one.
        let runtime = runtime();
        let mut poll = || waits = context.run(|| untrack(|| work.as_mut().poll(&mut polling))).is_pending();
        let Some(made) = made else { return runtime.enter(&mut poll) };
        let ((), new) = Scope::run(|| runtime.enter(&mut poll));
        // Its screen may have gone meanwhile. Then what it has just created goes too.
        if let Some(made) = made.upgrade() {
            made.borrow_mut().add(new);
        }
    });
    let goes_on = waits && !ENDED.take();
    // Dropped after the borrow: what a task holds may stop other tasks.
    let ended = TASKS.with_borrow_mut(|tasks| {
        if goes_on && let Some(task) = tasks.get_mut(&id) {
            task.work = Some(work);
            return None;
        }
        Some((tasks.remove(&id), work))
    });
    if ended.is_some() {
        inside(|| drop(ended));
    }
}

pub(crate) fn stop(id: u64) {
    if let Some(stopped) = TASKS.with_borrow_mut(|tasks| tasks.remove(&id)) {
        inside(|| drop(stopped));
    }
}

/// Stops everything before new code is loaded: the tasks are old code. Also at the end of a test.
pub(crate) fn forget_all() {
    let stopped = TASKS.with_borrow_mut(|tasks| std::mem::take(&mut **tasks));
    inside(|| drop(stopped));
}

/// Leaves the tasks where they are for ever. After a test has failed nobody knows what they need.
pub(crate) fn abandon() {
    std::mem::forget(TASKS.with_borrow_mut(|tasks| std::mem::take(&mut **tasks)));
}

/// Starts a task that no screen owns, and returns its number.
pub(crate) fn start(work: impl Future<Output = ()> + 'static) -> u64 {
    start_for(None, work)
}

fn start_for(made: Option<Weak<RefCell<Scope>>>, work: impl Future<Output = ()> + 'static) -> u64 {
    let id = NEXT_ID.replace(NEXT_ID.get() + 1);
    let task = Task { work: Some(Box::pin(work)), context: Context::current(), cause: crate::inspect::cause(), made };
    TASKS.with_borrow_mut(|tasks| tasks.insert(id, task));
    if RUNNING.get() {
        // Started by a task: it begins at once all the same.
        go_on(id);
    } else {
        RUNNING.set(true);
        go_on(id);
        RUNNING.set(false);
        run_ready();
    }
    id
}

/// Runs async code, at once up to the first `await` that has to wait.
///
/// Started while a screen is being built, it stops when that screen (or `if`
/// branch) is removed, with the signals, effects and tasks that it has created.
/// Started by a handler, it runs to its end, like a request does. In `ux!` a handler can be async itself:
/// `on_click: async move || { … }`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Clock() -> impl IntoView {
///     let seconds = signal(0);
///     spawn(async move {
///         loop {
///             sleep(1_000).await;
///             seconds.update(|seconds| *seconds += 1);
///         }
///     });
///     ux! { Text { "{seconds} s" } }
/// }
///
/// let app = uxide::headless::Headless::mount(Clock);
/// app.advance(3_000);
/// assert_eq!(app.texts(), ["3 s"]);
/// ```
pub fn spawn(work: impl Future<Output = ()> + 'static) {
    if !reactive::has_scope() {
        start(work);
        return;
    }
    let made = Rc::new(RefCell::new(Scope::default()));
    let id = start_for(Some(Rc::downgrade(&made)), work);
    reactive::own_task(id, made);
}

/// Whether a task still runs or waits.
pub(crate) fn is_alive(id: u64) -> bool {
    TASKS.with_borrow(|tasks| tasks.contains_key(&id))
}

/// What `ux!` makes of `on_click: async move || { … }`.
#[doc(hidden)]
pub fn handler(run: impl AsyncFn() + 'static) -> impl Fn() + 'static {
    let run = Rc::new(run);
    move || {
        let run = run.clone();
        spawn(async move { run().await });
    }
}

/// What `ux!` makes of `on_click: async move || { … }`: while the code waits, another tap does
/// nothing. So two quick taps do not create something twice.
#[doc(hidden)]
pub fn handler_once(run: impl AsyncFn() + 'static) -> impl Fn() + 'static {
    /// Free again however the task ends: also with a panic, or when its screen goes away.
    struct Busy(Rc<Cell<bool>>);
    impl Drop for Busy {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }
    let (run, busy) = (Rc::new(run), Rc::new(Cell::new(false)));
    move || {
        if busy.replace(true) {
            return;
        }
        let (run, busy) = (run.clone(), Busy(busy.clone()));
        spawn(async move {
            run().await;
            drop(busy);
        });
    }
}

/// What `ux!` makes of `on_select: async move |index| { … }`.
#[doc(hidden)]
pub fn handler_with<A: 'static>(run: impl AsyncFn(A) + 'static) -> impl Fn(A) + 'static {
    let run = Rc::new(run);
    move |argument| {
        let run = run.clone();
        spawn(async move { run(argument).await });
    }
}

// ---------------------------------------------------------------------------
// From callbacks to futures
// ---------------------------------------------------------------------------

struct Slot<T> {
    value: Option<T>,
    /// Nobody can send a value any more.
    closed: bool,
    waker: Option<Waker>,
}

struct Sender<T>(Rc<RefCell<Slot<T>>>);

impl<T> Sender<T> {
    fn send(self, value: T) {
        let waker = {
            let mut slot = self.0.borrow_mut();
            slot.value = Some(value);
            slot.closed = true;
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut slot = self.0.borrow_mut();
            slot.closed = true;
            slot.waker.take()
        };
        // Whoever drops this may be in the middle of something, so the task
        // goes on a little later.
        if let (Some(waker), Some(platform)) = (waker, try_platform()) {
            LET_DOWN.with_borrow_mut(|waiting| waiting.push(waker));
            platform.timeout(0, Box::new(wake_let_down));
        }
    }
}

/// Goes on with the tasks whose question was closed without an answer.
pub(crate) fn wake_let_down() {
    let waiting = LET_DOWN.with_borrow_mut(|waiting| std::mem::take(&mut **waiting));
    waiting.into_iter().for_each(Waker::wake);
}

/// The value given to a callback, or `None` if it was dropped instead: the
/// user closed the dialog or chose nothing. Made by [`answer`].
#[must_use = "an answer arrives with `.await`"]
pub struct Answer<T>(Rc<RefCell<Slot<T>>>);

impl<T> Future for Answer<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, polling: &mut Polling<'_>) -> Poll<Option<T>> {
        let mut slot = self.0.borrow_mut();
        let value = slot.value.take();
        if value.is_some() || slot.closed {
            return Poll::Ready(value);
        }
        slot.waker = Some(polling.waker().clone());
        Poll::Pending
    }
}

/// Turns a function that takes a callback into something to await.
///
/// ```
/// use uxide::prelude::*;
///
/// async fn choose(day: Signal<Date>, photo: Signal<Option<PickedFile>>) {
///     // `None` if the user closes the picker.
///     if let Some(date) = answer(|done| pick_date(day.get(), done)).await {
///         day.set(date);
///     }
///     photo.set(answer(|done| pick_photo(done)).await);
/// }
/// ```
pub fn answer<T: 'static>(ask: impl FnOnce(Box<dyn FnOnce(T)>)) -> Answer<T> {
    let slot = Rc::new(RefCell::new(Slot { value: None, closed: false, waker: None }));
    let sender = Sender(slot.clone());
    ask(Box::new(move |value| sender.send(value)));
    Answer(slot)
}

/// A value that is on its way: the answer of a request or of native code, or
/// the end of a pause.
#[must_use = "a reply arrives with `.await`"]
pub struct Reply<T>(Answer<T>);

impl<T> Future for Reply<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, polling: &mut Polling<'_>) -> Poll<T> {
        match Pin::new(&mut self.0).poll(polling) {
            Poll::Ready(Some(value)) => Poll::Ready(value),
            // It never comes, as with `Call::otherwise`: the task ends here.
            Poll::Ready(None) => {
                ENDED.set(true);
                Poll::Pending
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Waits, without stopping anything else.
pub fn sleep(milliseconds: u32) -> Reply<()> {
    Reply(answer(|done| after(milliseconds, move || done(()))))
}

impl IntoFuture for Request {
    type Output = Result<Response, String>;
    type IntoFuture = Reply<Self::Output>;

    /// Sends the request, as [`Request::send`] does.
    fn into_future(self) -> Self::IntoFuture {
        Reply(answer(|done| self.send(done)))
    }
}

impl Request {
    /// Sends the request now and decodes a successful JSON answer into `T`.
    /// Two of them started before the first `await` run at the same time.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// async fn total() -> Result<u32, String> {
    ///     let paid = Request::get("https://example.com/paid").fetch::<u32>();
    ///     let open = Request::get("https://example.com/open").fetch::<u32>();
    ///     Ok(paid.await? + open.await?)
    /// }
    /// ```
    pub fn fetch<T: uxv::Uxv + 'static>(self) -> Reply<Result<T, String>> {
        Reply(answer(|done| self.send_json(done)))
    }
}

/// Starts something with a callback now, for a future that ends with its answer.
pub(crate) fn reply<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> Reply<T> {
    Reply(answer(|done| start(Box::new(done))))
}

impl<M: WorksHere<List>, T: 'static, List> IntoFuture for Call<M, T, List> {
    type Output = T;
    type IntoFuture = Reply<T>;

    /// Starts the call, as [`Call::then`] does. Where [`Call::otherwise`]
    /// runs instead, the task ends.
    fn into_future(self) -> Reply<T> {
        Reply(answer(|done| self.then(done)))
    }
}

/// Whether the user picked the action of a [`Dialog`].
#[must_use = "a choice arrives with `.await`"]
pub struct Choice(Answer<()>);

impl Future for Choice {
    type Output = bool;

    fn poll(mut self: Pin<&mut Self>, polling: &mut Polling<'_>) -> Poll<bool> {
        Pin::new(&mut self.0).poll(polling).map(|confirmed| confirmed.is_some())
    }
}

impl IntoFuture for Dialog {
    type Output = bool;
    type IntoFuture = Choice;

    /// Asks, as [`Dialog::ask`] does, and says whether the user confirmed.
    fn into_future(self) -> Choice {
        Choice(answer(|done| self.ask(move || done(()))))
    }
}

// ---------------------------------------------------------------------------
// Other threads
// ---------------------------------------------------------------------------

struct Desk<T> {
    /// The result, or the message of a panic.
    result: Option<Result<T, String>>,
    waker: Option<Waker>,
}

/// The result of [`background`].
#[must_use = "the result arrives with `.await`"]
pub struct Background<T> {
    desk: Arc<Mutex<Desk<T>>>,
    /// Where there are no threads: what is still to be done.
    here: Option<Box<dyn FnOnce() -> T>>,
    /// Whether the screen had its turn before the work.
    waited: bool,
}

/// Computes something without stopping the user interface: on another thread, or
/// where [`Runtime::background`] takes it. In a browser a
/// closure cannot leave the only thread, so the screen is drawn first and stands
/// still while `work` runs. [`background_job`](crate::background_job) works there
/// too, says how far it is and can be stopped. Signals stay on the main thread:
/// read them before, and set them after the `await`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Sum() -> impl IntoView {
///     let sum = signal(0_u64);
///     ux! {
///         View {
///             Button { on_click: async move || sum.set(background(|| (1..=1_000).sum()).await), "Add up" }
///             Text { "{sum}" }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(Sum);
/// app.click("Add up");
/// assert_eq!(app.texts(), ["500500"]);
/// ```
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Background<T> {
    let desk = Arc::new(Mutex::new(Desk { result: None, waker: None }));
    if !cfg!(any(target_os = "ios", target_os = "android", uxide_gtk, uxide_windows)) {
        return Background { desk, here: Some(Box::new(work)), waited: !cfg!(target_arch = "wasm32") };
    }
    let own = desk.clone();
    let work = move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
            .map_err(|_| take_panic_message().unwrap_or_else(|| "The work in the background failed".to_string()));
        let waker = {
            let mut desk = own.lock().unwrap_or_else(PoisonError::into_inner);
            desk.result = Some(result);
            desk.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    };
    elsewhere(Box::new(work));
    Background { desk, here: None, waited: true }
}

// The work is never pinned: it is only called.
impl<T> Unpin for Background<T> {}

impl<T> Future for Background<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, polling: &mut Polling<'_>) -> Poll<T> {
        if !std::mem::replace(&mut self.waited, true) {
            let waker = polling.waker().clone();
            after(0, move || waker.wake());
            return Poll::Pending;
        }
        if let Some(work) = self.here.take() {
            return Poll::Ready(work());
        }
        let mut desk = self.desk.lock().unwrap_or_else(PoisonError::into_inner);
        match desk.result.take() {
            Some(Ok(value)) => Poll::Ready(value),
            Some(Err(message)) => {
                drop(desk);
                panic!("{message}")
            }
            None => {
                desk.waker = Some(polling.waker().clone());
                Poll::Pending
            }
        }
    }
}
