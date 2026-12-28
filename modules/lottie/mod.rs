//! Animations that designers hand over as Lottie files: the element [`Lottie`].

// It is not for Linux, where only its types are left.
#![cfg_attr(all(uxide_desktop, target_os = "linux"), allow(unused_imports, dead_code))]

use std::rc::Rc;

use serde_json::{Value, json};

use crate::context::{handler, handler_with};
use crate::module::ElementRef;
use crate::platform::platform;
use crate::prop::IntoProp;
use crate::reactive::untrack;
use crate::view::{Appear, Frame, IntoView, Native, Node, Prop, frame_methods, frame_number};

/// Plays a Lottie file: a tick after a payment, an empty state that moves. It fills
/// the space it gets, so give it a `height` or `grow`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Paid(done: Signal<bool>) -> impl IntoView {
///     ux! {
///         Lottie {
///             source: asset("success.json"),
///             height: 160,
///             label: "Paid",
///             on_end: move || done.set(true),
///         }
///     }
/// }
/// # let done = signal(false);
/// # let app = uxide::headless::Headless::mount(move || ux! { Paid { done: done } });
/// # app.native_event("Lottie", serde_json::json!({ "ended": true }));
/// # assert!(done.get());
/// ```
///
/// It plays at once and stays at its end. `playing` follows a signal, and with
/// `progress` the app itself moves the picture:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Download(done: Signal<f64>) -> impl IntoView {
///     ux! { Lottie { source: asset("download.json"), playing: false, progress: done, height: 120 } }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Download { done: signal(0.5) } });
/// # assert_eq!(app.native_data("Lottie").unwrap()["progress"], 0.5);
/// ```
///
/// Without a `label` it is decoration, and a screen reader leaves it out.
pub struct Lottie {
    source: Prop<String>,
    playing: Prop<bool>,
    speed: Prop<f64>,
    progress: Option<Prop<f64>>,
    repeat: bool,
    cover: bool,
    still: Option<f64>,
    ignore_reduced_motion: bool,
    on_end: Option<Rc<dyn Fn()>>,
    on_error: Option<Rc<dyn Fn(String)>>,
    frame: Frame,
}

impl Default for Lottie {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl Lottie {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Lottie {
            source: Prop::default(),
            playing: Prop::Static(true),
            speed: Prop::Static(1.0),
            progress: None,
            repeat: false,
            cover: false,
            still: None,
            ignore_reduced_motion: false,
            on_end: None,
            on_error: None,
            frame: Frame::here(),
        }
    }

    /// The address of the animation: `asset("success.json")`, or one on the web. A
    /// Lottie file in JSON, or a `.lottie` file, which is a smaller one with its
    /// pictures. Another one starts from its beginning, and an empty address shows
    /// nothing.
    pub fn source<M>(mut self, source: impl IntoProp<String, M>) -> Self {
        self.source = source.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn source_with<S: Into<String>>(mut self, source: impl Fn() -> S + 'static) -> Self {
        self.source = Prop::Dynamic(Rc::new(move || source().into()));
        self
    }

    /// Whether it moves; `true` without it. It goes on from where it stopped, and
    /// from the start if it had come to its end.
    pub fn playing<M>(mut self, playing: impl IntoProp<bool, M>) -> Self {
        self.playing = playing.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn playing_with(mut self, playing: impl Fn() -> bool + 'static) -> Self {
        self.playing = Prop::Dynamic(Rc::new(playing));
        self
    }

    /// How fast it plays: 1 is the speed of the file, and with 0 it stands still.
    pub fn speed<M>(mut self, speed: impl IntoProp<f64, M>) -> Self {
        self.speed = speed.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn speed_with<N: Into<f64>>(mut self, speed: impl Fn() -> N + 'static) -> Self {
        self.speed = Prop::Dynamic(Rc::new(move || speed().into()));
        self
    }

    /// A place from 0, the start, to 1, the end. It goes there when this changes, and
    /// plays on from there if it is `playing`.
    pub fn progress<M>(mut self, progress: impl IntoProp<f64, M>) -> Self {
        self.progress = Some(progress.into_prop());
        self
    }

    #[doc(hidden)]
    pub fn progress_with<N: Into<f64>>(mut self, progress: impl Fn() -> N + 'static) -> Self {
        self.progress = Some(Prop::Dynamic(Rc::new(move || progress().into())));
        self
    }

    /// Whether it starts again at the end.
    pub fn repeat(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// Whether the animation fills the whole space and loses its edges. Without it
    /// all of it is there, in the middle.
    pub fn cover(mut self, cover: bool) -> Self {
        self.cover = cover;
        self
    }

    /// What people see who asked their system for less motion, from 0 to 1. Without
    /// it the end, or the middle of one that repeats.
    pub fn still(mut self, place: impl Into<f64>) -> Self {
        self.still = Some(place.into());
        self
    }

    /// Plays also for people who asked their system for less motion. Only for an
    /// animation that explains something by moving.
    pub fn ignore_reduced_motion(mut self, ignore: bool) -> Self {
        self.ignore_reduced_motion = ignore;
        self
    }

    /// Runs when it has come to its end, not with `repeat`. For people who asked for
    /// less motion that is at once, so what comes next does not wait for them.
    #[track_caller]
    pub fn on_end(mut self, run: impl Fn() + 'static) -> Self {
        self.on_end = Some(Rc::new(handler("on_end", run)));
        self
    }

    /// Runs with the reason when the file cannot be loaded or shown. Without this
    /// a message over the app says it.
    #[track_caller]
    pub fn on_error(mut self, run: impl Fn(String) + 'static) -> Self {
        self.on_error = Some(Rc::new(handler_with("on_error", run)));
        self
    }

    frame_methods!();
}

/// A place in the animation, whatever the app has computed.
fn place(progress: f64) -> f64 {
    if progress.is_nan() { 0.0 } else { progress.clamp(0.0, 1.0) }
}

/// The libraries for it are those of phones and browsers.
#[cfg(all(uxide_desktop, target_os = "linux"))]
impl crate::targets::Fits for Lottie {
    const HERE: bool = false;

    fn shown(self) -> Node {
        Node::Fragment(Vec::new())
    }
}

#[cfg(not(all(uxide_desktop, target_os = "linux")))]
impl IntoView for Lottie {
    // A debug build for iOS sees from the compiled code whether the app uses this, and
    // needs the library. Without `#[inline]` the code would be in every app.
    #[inline]
    fn into_view(self) -> Node {
        let Lottie {
            source,
            playing,
            speed,
            progress,
            repeat,
            cover,
            still,
            ignore_reduced_motion,
            on_end,
            on_error,
            frame,
        } = self;
        let still = place(still.unwrap_or(if repeat { 0.5 } else { 1.0 }));
        let shown = source.clone();
        let mut native = Native::new("Lottie")
            .swift("UxideLottieView")
            .kotlin("dev.uxide.LottieView")
            .js("uxide-lottie")
            .data_with(move || {
                let speed = speed.current();
                json!({
                    "source": source.current(),
                    // No platform knows what to do with a speed of 0.
                    "playing": playing.current() && speed > 0.0,
                    "speed": if speed > 0.0 { speed } else { 1.0 },
                    "progress": progress.as_ref().map(|progress| place(progress.current())),
                    "repeat": repeat,
                    "cover": cover,
                    "still": still,
                    "moves": ignore_reduced_motion,
                })
            })
            .on_event(move |event: Value| match (event["error"].as_str(), &on_error) {
                (Some(reason), Some(run)) => run(reason.to_string()),
                (Some(reason), None) => {
                    let source = untrack(|| shown.current());
                    let name = source.rsplit('/').next().unwrap_or_default();
                    platform().show_error(&format!("The animation {name} cannot be shown: {reason}"));
                }
                _ => on_end.iter().for_each(|run| run()),
            });
        native.frame = frame;
        native.into_view()
    }
}

#[cfg(all(test, not(all(uxide_desktop, target_os = "linux"))))]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn an_animation_follows_its_signals() {
        let (playing, speed, file) = (signal(false), signal(1.0), signal("a.json"));
        let app = Headless::mount(move || {
            ux! { Lottie { source: move || asset(file.get()), playing: playing, speed: speed, repeat: true, height: 80 } }
        });
        let now = || app.native_data("Lottie").unwrap();
        assert_eq!((&now()["source"], &now()["playing"]), (&json!("asset:a.json"), &json!(false)));
        playing.set(true);
        file.set("b.lottie");
        assert_eq!((&now()["source"], &now()["playing"]), (&json!("asset:b.lottie"), &json!(true)));
        speed.set(0.0);
        assert_eq!((&now()["playing"], &now()["speed"]), (&json!(false), &json!(1.0)), "it stands still");
    }

    #[test]
    fn progress_stays_between_the_start_and_the_end() {
        let done = signal(0.25);
        let app = Headless::mount(move || {
            ux! { Lottie { source: "a.json", playing: false, progress: move || done.get() * 2.0, height: 80 } }
        });
        let now = || app.native_data("Lottie").unwrap()["progress"].clone();
        assert_eq!(now(), 0.5);
        done.set(7.0);
        assert_eq!(now(), 1.0);
        done.set(f64::NAN);
        assert_eq!(now(), 0.0);
    }

    #[test]
    fn who_wants_less_motion_sees_the_end_or_the_middle_of_a_loop() {
        let still = |make: fn() -> Lottie| {
            let app = Headless::mount(make);
            app.native_data("Lottie").unwrap()["still"].clone()
        };
        assert_eq!(still(|| Lottie::new().source("a.json")), 1.0);
        assert_eq!(still(|| Lottie::new().source("a.json").repeat(true)), 0.5);
        assert_eq!(still(|| Lottie::new().source("a.json").repeat(true).still(0)), 0.0);
    }

    #[test]
    fn the_end_and_an_error_reach_the_app() {
        let log = signal(Vec::<String>::new());
        let app = Headless::mount(move || {
            ux! {
                Lottie {
                    source: "a.json",
                    height: 80,
                    on_end: move || log.update(|log| log.push("end".into())),
                    on_error: move |reason| log.update(|log| log.push(reason)),
                }
            }
        });
        app.native_event("Lottie", json!({ "ended": true }));
        app.native_event("Lottie", json!({ "error": "status 404" }));
        assert_eq!(log.get(), ["end", "status 404"]);
        assert!(app.errors().is_empty());
    }

    #[test]
    fn an_error_that_nobody_handles_is_shown_instead_of_an_empty_box() {
        let app = Headless::mount(|| ux! { Lottie { source: "https://example.com/a.json", height: 80 } });
        app.native_event("Lottie", json!({ "error": "status 404" }));
        assert_eq!(app.errors(), ["The animation a.json cannot be shown: status 404"]);
    }
}
