//! Code that runs once for each frame the screen shows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::platform::{guard, platform};
use crate::reactive::{batch, effect, on_cleanup};
use crate::tasks::{Reply, reply};
use crate::window::{AppState, app_state};

type Frame = Rc<dyn Fn(f64)>;

thread_local! {
    static FRAMES: RefCell<Vec<(u64, Frame)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
    /// Whether the platform was asked for the next frame.
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Runs before each new frame, until the screen (or `if` branch) being built now
/// is removed. For movements that no ready animation covers, such as physics or
/// a chart that follows a finger. `time` is when the frame began, in
/// milliseconds on the clock of [`now`](crate::now).
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Ball() -> impl IntoView {
///     let (height, speed) = (signal(100.0), signal(0.0));
///     let last = signal(None);
///     on_frame(move |time| {
///         // Frames do not come equally fast on every screen.
///         let passed = (time - last.get().unwrap_or(time)) / 1_000.0;
///         last.set(Some(time));
///         speed.update(|speed| *speed -= 980.0 * passed);
///         height.update(|height| *height = (*height + speed.get() * passed).max(0.0));
///     });
///     ux! { View { offset_y: move || 100.0 - height.get(), width: 20, height: 20, background: Color::Accent } }
/// }
/// # let height = signal(0.0);
/// # let app = uxide::headless::Headless::mount(move || { on_frame(move |time| height.set(time)); ux! { Ball {} } });
/// # app.advance(100);
/// # assert!(height.get() > 0.0);
/// ```
///
/// Signals changed in it update each view once for the frame. It stops while the
/// app is in the background. In a test, time that passes with
/// [`Headless::advance`](crate::headless::Headless::advance) brings a frame every
/// 16 milliseconds.
///
/// Every frame costs battery, so put it into an `if` branch that is there only
/// while something moves, and use `animate` where that is enough.
#[track_caller]
pub fn on_frame(run: impl Fn(f64) + 'static) {
    let own = NEXT.replace(NEXT.get() + 1);
    let run: Frame = Rc::new(crate::context::handler_with("on_frame", run));
    FRAMES.with_borrow_mut(|frames| frames.push((own, run)));
    on_cleanup(move || {
        let _ = FRAMES.try_with(|frames| frames.borrow_mut().retain(|(id, _)| *id != own));
    });
    // Asks again when the user comes back to the app.
    effect(|| {
        if app_state() != AppState::Background {
            ask();
        }
    });
}

/// Waits for the next frame and returns its time, as [`on_frame`] does: for a
/// moment after a change is on the screen, or a movement written as a loop.
///
/// ```
/// use uxide::prelude::*;
///
/// async fn fade(opacity: Signal<f64>) {
///     let start = next_frame().await;
///     while opacity.get() > 0.0 {
///         opacity.set(1.0 - (next_frame().await - start) / 300.0);
///     }
/// }
/// # let opacity = signal(1.0);
/// # let app = uxide::headless::Headless::mount(move || { spawn(fade(opacity)); "" });
/// # app.advance(400);
/// # assert!(opacity.get() <= 0.0);
/// ```
pub fn next_frame() -> Reply<f64> {
    reply(|done| platform().frame(done))
}

/// Forgets the app of another test.
pub(crate) fn forget() {
    ASKED.set(false);
    let _old = FRAMES.take();
}

fn ask() {
    if !ASKED.replace(true) {
        platform().frame(Box::new(draw));
    }
}

fn draw(time: f64) {
    ASKED.set(false);
    if app_state_now() == AppState::Background {
        return;
    }
    let frames = FRAMES.with_borrow(Clone::clone);
    batch(|| {
        for (id, run) in frames {
            // One of the others may have removed it.
            if FRAMES.with_borrow(|frames| frames.iter().any(|(own, _)| *own == id)) {
                guard(|| run(time));
            }
        }
    });
    if FRAMES.with_borrow(|frames| !frames.is_empty()) {
        ask();
    }
}

fn app_state_now() -> AppState {
    crate::reactive::untrack(app_state)
}
