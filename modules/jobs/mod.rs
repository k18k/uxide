//! Long computations that say how far they are, can be stopped, and do not stop
//! the screen in a browser either.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context as Polling, Poll, Waker};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::platform::after;
use crate::reactive::batch;

/// What a computation started with [`background_job`] has in its hands.
pub struct Job<P> {
    stopped: Arc<AtomicBool>,
    report: Box<dyn Fn(P)>,
}

impl<P> Job<P> {
    /// Tells the app how far it is, or hands over a part of the result. It
    /// arrives in [`BackgroundJob::on_report`], on the main thread.
    pub fn report(&self, value: P) {
        (self.report)(value);
    }

    /// Whether nobody wants the result any more. Look now and then, and return
    /// early: a thread cannot be stopped from outside. In a browser the work ends
    /// by itself.
    pub fn is_cancelled(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// Stops a [`background_job`], from any place and any thread.
#[derive(Clone)]
pub struct Stopper {
    stopped: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl PartialEq for Stopper {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.stopped, &other.stopped)
    }
}

impl Stopper {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        let waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

// Each platform needs some of them.
#[allow(dead_code)]
enum News<P, O> {
    Report(P),
    Done(O),
    Failed(String),
    /// The browser does not let the page work elsewhere.
    DoItHere,
}

struct Shared<P, O> {
    news: Mutex<Vec<News<P, O>>>,
    stopper: Stopper,
}

impl<P, O> Shared<P, O> {
    fn tell(&self, news: News<P, O>) {
        self.news.lock().unwrap_or_else(PoisonError::into_inner).push(news);
        let waker = self.stopper.waker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

type Work<P, O> = Box<dyn FnOnce(&Job<P>) -> O>;

/// A running [`background_job`]. `.await` gives its result, or `None` when it was
/// stopped. It is stopped too when this is dropped, as when the screen that waits
/// for it goes away.
#[must_use = "the work stops when this is dropped: `.await` its result"]
pub struct BackgroundJob<P, O> {
    shared: Arc<Shared<P, O>>,
    on_report: Option<Box<dyn Fn(P)>>,
    /// Where there is no other thread: what is still to be done.
    here: Option<Work<P, O>>,
    /// Whether the last reports are so new that the screen shows them only now.
    resting: Arc<AtomicBool>,
    /// Ends the worker of a browser.
    end: Cell<Option<crate::module::Cancel>>,
}

/// Does a long computation on another thread, in a browser in a worker, while
/// the user goes on. It can report how far it is, and be stopped:
///
/// ```
/// use uxide::prelude::*;
///
/// fn add_up(job: &Job<f64>, numbers: Vec<u64>) -> u64 {
///     let mut sum = 0;
///     for (index, number) in numbers.iter().enumerate() {
///         if job.is_cancelled() {
///             break;
///         }
///         sum += number;
///         job.report((index + 1) as f64 / numbers.len() as f64);
///     }
///     sum
/// }
///
/// #[component]
/// fn Sum() -> impl IntoView {
///     let (sum, done) = (signal(None), signal(0.0));
///     // It ends with this screen.
///     spawn(async move {
///         sum.set(background_job(add_up, vec![1, 2, 3]).on_report(move |part| done.set(part)).await);
///     });
///     ux! {
///         View {
///             Text { text: move || format!("{:.0}%", done.get() * 100.0) }
///             Text { text: move || format!("{:?}", sum.get()) }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(Sum);
/// assert_eq!(app.texts(), ["100%", "Some(6)"]);
/// ```
///
/// `work` is a function, or a closure that captures nothing: a browser starts it in
/// a copy of the app with a memory of its own. So everything it needs is in
/// `input`, and what goes in and out is written as JSON there, which is why the
/// types need serde. On iOS and Android nothing is copied. For something short,
/// [`background`](crate::background) takes any closure.
///
/// In a test with `Headless` the work is done at once, before the call returns. Work
/// that ends only when it is stopped never ends there: test it with `uxide test`.
pub fn background_job<P, I, O>(work: fn(&Job<P>, I) -> O, input: I) -> BackgroundJob<P, O>
where
    P: Serialize + DeserializeOwned + Send + 'static,
    I: Serialize + DeserializeOwned + Send + 'static,
    O: Serialize + DeserializeOwned + Send + 'static,
{
    let stopper = Stopper { stopped: Arc::default(), waker: Arc::default() };
    let shared = Arc::new(Shared { news: Mutex::default(), stopper });
    let (here, end) = start(work, input, shared.clone());
    BackgroundJob { shared, on_report: None, here, resting: Arc::default(), end: Cell::new(end) }
}

/// What [`start`] returns: the work itself if it may have to be done here, and
/// how to end it elsewhere.
type Started<P, O> = (Option<Work<P, O>>, Option<crate::module::Cancel>);

#[cfg(any(target_os = "ios", target_os = "android", all(uxide_desktop, not(target_family = "wasm"))))]
fn start<P, I, O>(work: fn(&Job<P>, I) -> O, input: I, shared: Arc<Shared<P, O>>) -> Started<P, O>
where
    P: Send + 'static,
    I: Send + 'static,
    O: Send + 'static,
{
    crate::tasks::elsewhere(Box::new(move || {
        let (stopped, reports) = (shared.stopper.stopped.clone(), shared.clone());
        let own = Job { stopped, report: Box::new(move |value| reports.tell(News::Report(value))) };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&own, input)));
        shared.tell(result.map_or_else(
            |_| {
                let message = crate::platform::take_panic_message();
                News::Failed(message.unwrap_or_else(|| "The work in the background failed".to_string()))
            },
            News::Done,
        ));
    }));
    (None, None)
}

#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
fn start<P, I, O>(work: fn(&Job<P>, I) -> O, input: I, shared: Arc<Shared<P, O>>) -> Started<P, O>
where
    P: Serialize + DeserializeOwned + 'static,
    I: Serialize + DeserializeOwned + 'static,
    O: Serialize + DeserializeOwned + 'static,
{
    let input = serde_json::to_string(&input).unwrap_or_default();
    let end = worker::start(work, &input, shared);
    let here: Work<P, O> = Box::new(move |own| match serde_json::from_str(&input) {
        Ok(input) => work(own, input),
        Err(error) => panic!("the input of a job cannot be read again: {error}"),
    });
    (Some(here), Some(end))
}

/// In a test there is one thread, so that it always goes the same way, and a package has
/// only one.
#[cfg(any(
    target_os = "wasi",
    not(any(target_os = "ios", target_os = "android", target_arch = "wasm32", uxide_desktop))
))]
fn start<P: 'static, I: 'static, O: 'static>(
    work: fn(&Job<P>, I) -> O,
    input: I,
    shared: Arc<Shared<P, O>>,
) -> Started<P, O> {
    shared.tell(News::DoItHere);
    (Some(Box::new(move |own| work(own, input))), None)
}

impl<P: 'static, O> BackgroundJob<P, O> {
    /// Runs with everything that the work reports, in its order. Many reports in
    /// a short time come together, once for a frame, and update each view once.
    #[track_caller]
    pub fn on_report(mut self, run: impl Fn(P) + 'static) -> Self {
        self.on_report = Some(Box::new(crate::context::handler_with("on_report", run)));
        self
    }

    /// For a button that stops the work.
    ///
    /// ```
    /// use uxide::jobs::Stopper;
    /// use uxide::prelude::*;
    ///
    /// fn count(job: &Job<u32>, to: u32) -> u32 {
    ///     (0..to).take_while(|_| !job.is_cancelled()).count() as u32
    /// }
    ///
    /// #[component]
    /// fn Count() -> impl IntoView {
    ///     let stopper = signal(None::<Stopper>);
    ///     ux! {
    ///         View {
    ///             Button {
    ///                 on_click: async move || {
    ///                     let job = background_job(count, 1_000_000);
    ///                     stopper.set(Some(job.stopper()));
    ///                     let _count = job.await; // `None` if the user stopped it
    ///                     stopper.set(None);
    ///                 },
    ///                 "Count"
    ///             }
    ///             if let Some(running) = stopper.get() {
    ///                 Button { on_click: move || running.stop(), "Stop" }
    ///             }
    ///         }
    ///     }
    /// }
    /// ```
    pub fn stopper(&self) -> Stopper {
        self.shared.stopper.clone()
    }
}

impl<P, O> Drop for BackgroundJob<P, O> {
    fn drop(&mut self) {
        self.shared.stopper.stopped.store(true, Ordering::Relaxed);
        if let Some(end) = self.end.take() {
            end();
        }
    }
}

// Nothing in it is ever pinned.
impl<P, O> Unpin for BackgroundJob<P, O> {}

impl<P: 'static, O: 'static> Future for BackgroundJob<P, O> {
    type Output = Option<O>;

    fn poll(mut self: Pin<&mut Self>, polling: &mut Polling<'_>) -> Poll<Option<O>> {
        /// Milliseconds between two rounds of reports.
        const REST: u32 = 16;
        // Before looking: whoever tells something from now on wakes the task.
        *self.shared.stopper.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(polling.waker().clone());
        if self.shared.stopper.stopped.load(Ordering::Relaxed) {
            return Poll::Ready(None);
        }
        if self.resting.load(Ordering::Relaxed) {
            return Poll::Pending;
        }
        let news = std::mem::take(&mut *self.shared.news.lock().unwrap_or_else(PoisonError::into_inner));
        let has_reports = news.iter().any(|news| matches!(news, News::Report(_)));
        let mut end = None;
        batch(|| {
            for news in news {
                match news {
                    News::Report(value) => {
                        if let Some(run) = &self.on_report {
                            run(value);
                        }
                    }
                    end_of_it => end = Some(end_of_it),
                }
            }
        });
        match end {
            Some(News::Done(result)) => return Poll::Ready(Some(result)),
            Some(News::Failed(message)) => panic!("{message}"),
            Some(News::DoItHere) => {
                let report = self.on_report.take().unwrap_or_else(|| Box::new(drop));
                let own = Job { stopped: self.shared.stopper.stopped.clone(), report };
                if let Some(work) = self.here.take() {
                    return Poll::Ready(Some(work(&own)));
                }
            }
            _ => {}
        }
        if has_reports {
            self.resting.store(true, Ordering::Relaxed);
            let (resting, waker) = (self.resting.clone(), polling.waker().clone());
            after(REST, move || {
                resting.store(false, Ordering::Relaxed);
                waker.wake();
            });
        }
        Poll::Pending
    }
}

/// The browser's threads. A worker starts the same compiled code once more, with
/// a memory of its own, so a function has the same number there as here.
#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
pub(crate) mod worker {
    use std::rc::Rc;
    use std::sync::Arc;

    use js_sys::{Function, Object, Reflect};
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};
    use wasm_bindgen::{JsCast, JsValue};

    use super::{Job, News, Shared};
    use crate::module::{Cancel, NativeCall};
    use crate::platform::platform;

    type Work<P, I, O> = fn(&Job<P>, I) -> O;
    type Run = fn(&JsValue);

    pub(super) fn start<P, I, O>(work: Work<P, I, O>, input: &str, shared: Arc<Shared<P, O>>) -> Cancel
    where
        P: Serialize + DeserializeOwned + 'static,
        I: DeserializeOwned + 'static,
        O: Serialize + DeserializeOwned + 'static,
    {
        let run: Run = run::<P, I, O>;
        let reply = move |answer: &str| {
            let answer: Value = serde_json::from_str(answer).unwrap_or_default();
            let answer = answer.get("Ok").unwrap_or(&answer);
            let text = |name: &str| answer[name].as_str();
            let unreadable = |error: serde_json::Error| News::Failed(format!("unexpected answer of a job: {error}"));
            shared.tell(if let Some(report) = text("report") {
                serde_json::from_str(report).map_or_else(unreadable, News::Report)
            } else if let Some(result) = text("done") {
                serde_json::from_str(result).map_or_else(unreadable, News::Done)
            } else if let Some(message) = text("error") {
                News::Failed(message.to_string())
            } else {
                News::DoItHere
            });
        };
        platform().native_call(NativeCall {
            module: "Jobs",
            swift: "",
            kotlin: "",
            js: "UxideJobs",
            function: "run",
            arguments: json!({ "run": run as usize, "work": work as usize, "input": input }).to_string(),
            events: true,
            reply: Rc::new(reply),
        })
    }

    /// What the worker got, or `None` on a page.
    pub(crate) fn job() -> Option<JsValue> {
        Reflect::get(&js_sys::global(), &JsValue::from_str("uxideJob")).ok().filter(|job| job.is_object())
    }

    fn number(job: &JsValue, name: &str) -> usize {
        Reflect::get(job, &JsValue::from_str(name)).ok().and_then(|value| value.as_f64()).unwrap_or_default() as usize
    }

    /// Called in the worker instead of the app.
    pub(crate) fn work(job: &JsValue) {
        // SAFETY: `start` made this number from a function of this type. The page
        // hands its own compiled code to the worker, where the table of functions
        // is the same.
        let run: Run = unsafe { std::mem::transmute(number(job, "run")) };
        run(job);
    }

    fn post(name: &str, text: &str) {
        let (global, message) = (js_sys::global(), Object::new());
        let _ = Reflect::set(&message, &JsValue::from_str(name), &JsValue::from_str(text));
        if let Ok(post) = Reflect::get(&global, &JsValue::from_str("postMessage")) {
            let _ = post.unchecked_into::<Function>().call1(&global, &message);
        }
    }

    fn run<P, I, O>(job: &JsValue)
    where
        P: Serialize + 'static,
        I: DeserializeOwned + 'static,
        O: Serialize + 'static,
    {
        // A panic ends the worker, so say why before it does.
        std::panic::set_hook(Box::new(|info| post("error", &info.to_string())));
        // SAFETY: as in `work`; `start` made both numbers for the same types.
        let work: Work<P, I, O> = unsafe { std::mem::transmute(number(job, "work")) };
        let input = Reflect::get(job, &JsValue::from_str("input")).ok().and_then(|input| input.as_string());
        let input = match serde_json::from_str(&input.unwrap_or_default()) {
            Ok(input) => input,
            Err(error) => return post("error", &format!("the input of a job cannot be read again: {error}")),
        };
        let write = |value: &dyn Fn() -> serde_json::Result<String>| value().unwrap_or_default();
        let own = Job {
            stopped: Arc::default(),
            report: Box::new(move |value: P| post("report", &write(&|| serde_json::to_string(&value)))),
        };
        let result = work(&own, input);
        post("done", &write(&|| serde_json::to_string(&result)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    fn halves(job: &Job<u32>, number: u32) -> u32 {
        job.report(number / 2);
        job.report(number / 4);
        number
    }

    #[test]
    fn a_job_reports_and_then_gives_its_result() {
        let app = Headless::mount(|| {
            let seen = signal(Vec::new());
            spawn(async move {
                let report = move |number| seen.update(|seen: &mut Vec<u32>| seen.push(number));
                let result = background_job(halves, 8).on_report(report).await;
                report(result.unwrap());
            });
            ux! { Text { text: move || format!("{:?}", seen.get()) } }
        });
        assert_eq!(app.texts(), ["[4, 2, 8]"]);
    }

    #[test]
    fn a_stopped_job_has_no_result() {
        let app = Headless::mount(|| {
            let text = signal(String::new());
            spawn(async move {
                let job = background_job(halves, 8);
                job.stopper().stop();
                text.set(format!("{:?}", job.await));
            });
            ux! { Text { text: text } }
        });
        assert_eq!(app.texts(), ["None"]);
    }

    #[test]
    fn a_closure_that_captures_nothing_is_a_job_too() {
        let app = Headless::mount(|| {
            let text = signal(0);
            spawn(async move {
                let sum = background_job(|_: &Job<()>, numbers: Vec<i32>| numbers.iter().sum::<i32>(), vec![1, 2]);
                text.set(sum.await.unwrap());
            });
            ux! { Text { "{text}" } }
        });
        assert_eq!(app.texts(), ["3"]);
    }
}
