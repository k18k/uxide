//! Time for a server. The timers of [`tasks`](crate::tasks) belong to the screen of an
//! app, and a server has none.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

/// Is done after some time. In a browser it never is: nobody serves there but a test.
pub(crate) struct Alarm {
    #[cfg(not(target_family = "wasm"))]
    set: clock::Set,
}

#[cfg(target_family = "wasm")]
impl Alarm {
    pub(crate) fn after(_: Duration) -> Self {
        Alarm {}
    }
}

#[cfg(target_family = "wasm")]
impl Future for Alarm {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        Poll::Pending
    }
}

#[cfg(not(target_family = "wasm"))]
impl Alarm {
    pub(crate) fn after(time: Duration) -> Self {
        Alarm { set: clock::Set::after(time) }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Future for Alarm {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        self.set.poll(context)
    }
}

#[cfg(not(target_family = "wasm"))]
mod clock {
    use std::collections::BTreeMap;
    use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
    use std::task::{Context, Poll, Waker};
    use std::time::{Duration, Instant};

    /// Who to wake, by the time and a number of their own.
    type Waiting = BTreeMap<(Instant, u64), Waker>;

    static WAITING: Mutex<(Waiting, u64)> = Mutex::new((BTreeMap::new(), 0));
    static CHANGED: Condvar = Condvar::new();
    static THREAD: Once = Once::new();

    fn waiting() -> MutexGuard<'static, (Waiting, u64)> {
        WAITING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) struct Set {
        at: Option<Instant>,
        /// Under which it waits, once somebody has asked.
        key: Option<(Instant, u64)>,
    }

    impl Set {
        pub(super) fn after(time: Duration) -> Self {
            // A time too far away for the clock never comes.
            Set { at: Instant::now().checked_add(time), key: None }
        }

        pub(super) fn poll(&mut self, context: &mut Context<'_>) -> Poll<()> {
            let Some(at) = self.at else { return Poll::Pending };
            if Instant::now() >= at {
                self.forget();
                return Poll::Ready(());
            }
            THREAD.call_once(|| {
                std::thread::Builder::new().name("uxide-clock".into()).spawn(run).expect("no thread for the clock");
            });
            let mut waiting = waiting();
            let key = *self.key.get_or_insert_with(|| {
                waiting.1 += 1;
                (at, waiting.1)
            });
            let is_first = waiting.0.first_key_value().is_none_or(|(first, _)| key < *first);
            waiting.0.insert(key, context.waker().clone());
            drop(waiting);
            if is_first {
                CHANGED.notify_one();
            }
            Poll::Pending
        }

        fn forget(&mut self) {
            if let Some(key) = self.key.take() {
                let _waker = waiting().0.remove(&key);
            }
        }
    }

    impl Drop for Set {
        fn drop(&mut self) {
            self.forget();
        }
    }

    /// The one thread that waits for all of them.
    fn run() {
        let mut now_waiting = waiting();
        loop {
            let now = Instant::now();
            let next = now_waiting.0.first_key_value().map(|(key, _)| *key);
            now_waiting = match next {
                Some(key) if key.0 <= now => {
                    let waker = now_waiting.0.remove(&key);
                    // Waking may run code that sets another alarm.
                    drop(now_waiting);
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                    waiting()
                }
                Some((at, _)) => CHANGED.wait_timeout(now_waiting, at - now).unwrap_or_else(PoisonError::into_inner).0,
                None => CHANGED.wait(now_waiting).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}
