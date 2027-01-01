//! Calls that ring like those of the phone itself.

use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::notifications::PushToken;

#[native_module(ios = "UxideRinging", android = "dev.uxide.Ringing")]
trait Calls {
    #[inline]
    fn ring(ring: Ring);
    #[inline]
    fn call(ring: Ring);
    #[inline]
    fn connected(id: String);
    #[inline]
    fn stop(id: String);
    #[inline]
    fn mute(id: String, on: bool);
    #[inline]
    fn tokens() -> Events<PushToken>;
}

/// The calls of the app, which the phone treats as its own: those that come in ring, and on iOS those with
/// [`CallSound`](crate::call_sound::CallSound) are on the lock screen with their buttons. On iOS they are calls of the
/// system (CallKit). On Android one that comes in has a screen over the lock screen and a notification.
///
/// A [`Ring`] begins one. Those that come in usually begin with
/// [`Notifications::on_wake`](crate::Notifications::on_wake), which can answer with
/// [`Wake::Ring`](crate::notifications::Wake::Ring).
pub struct Ringing;

impl Ringing {
    /// The other side has answered a call that the user has started with [`Ring::call`]: from now on the system
    /// counts its time.
    #[inline]
    pub fn connected(id: impl Into<String>) {
        Calls::connected(id.into()).or(|| ()).run();
    }

    /// The call is over: nobody waits any more, somebody has answered on another device, or one side has hung up.
    #[inline]
    pub fn stop(id: impl Into<String>) {
        Calls::stop(id.into()).or(|| ()).run();
    }

    /// The user has muted the call in the app, and the screen of the system should show it. Only iOS has one.
    #[inline]
    pub fn mute(id: impl Into<String>, on: bool) {
        Calls::mute(id.into(), on).or(|| ()).run();
    }

    /// Runs with what happens to a call, also when the app has no screen. Call it in the function marked
    /// `#[uxide::wake]`. An answered call opens the app at its `link` by itself.
    #[inline]
    pub fn on_event(run: impl AsyncFn(String, RingEvent) + 'static) {
        let run = std::rc::Rc::new(run);
        crate::wake::hear("call", move |said, done| {
            let said: Value = serde_json::from_str(&said).unwrap_or_default();
            let event = match said["what"].as_str() {
                Some("rings") => RingEvent::Rings,
                Some("answered") => RingEvent::Answered,
                Some("ended") => RingEvent::Ended,
                Some("muted") => RingEvent::Muted(true),
                Some("unmuted") => RingEvent::Muted(false),
                _ => RingEvent::Declined,
            };
            let (run, id) = (run.clone(), said["id"].as_str().unwrap_or_default().to_string());
            crate::tasks::start(async move {
                run(id, event).await;
                done(String::new());
            });
        });
    }

    /// Runs with the token for calls, on iOS only: Apple starts an app for a call with a message of its own
    /// kind (`apns-push-type: voip`, to the topic `<id of the app>.voip`), and only for that the phone rings
    /// while the app is closed. On Android the usual message is enough, and nothing comes here.
    #[inline]
    pub fn on_token(run: impl Fn(PushToken) + 'static) {
        if cfg!(target_os = "ios") {
            Calls::tokens().or_nothing().each(run);
        }
    }
}

/// What happens to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingEvent {
    /// It begins to ring. See whether the caller still waits, and [`stop`](Ringing::stop) it when not.
    Rings,
    /// The app opens at the `link` and has the call from now on.
    Answered,
    Declined,
    /// The user has hung up on a screen of the system: a call that began with [`Ring::call`], or an answered one with
    /// [`own_sound`](Ring::own_sound). It also comes when the system does not allow a call.
    Ended,
    /// The same with its microphone. It also comes after [`mute`](Ringing::mute).
    Muted(bool),
}

/// A call, for the phone to ring or for the user to start.
///
/// ```
/// use uxide::prelude::*;
/// use uxide::ringing::{Ring, Ringing};
///
/// #[component]
/// fn Friend() -> impl IntoView {
///     // `connected` when the other side answers, and `stop` at the end.
///     let call = || Ring::new("7", "Ada").video().link("/calls/7").call();
///     ux! {
///         View {
///             Button { on_click: call, "Call Ada" }
///             Button { on_click: || Ringing::stop("7"), "Hang up" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Friend);
/// # app.click("Call Ada");
/// # app.click("Hang up");
/// # assert!(app.native_calls()[0].starts_with("Calls.call("));
/// # assert_eq!(app.native_calls()[1], r#"Calls.stop({"id":"7"})"#);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "`call` starts it, `ring` lets the phone ring"]
pub struct Ring {
    id: String,
    name: String,
    text: String,
    is_video: bool,
    own_sound: bool,
    link: String,
    seconds: u32,
}

impl Ring {
    /// `id` is whatever tells your calls apart, and `name` who is on the other side.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Ring {
            id: id.into(),
            name: name.into(),
            text: String::new(),
            is_video: false,
            own_sound: false,
            link: "/".into(),
            seconds: 30,
        }
    }

    /// What it is, such as "Video call". Android shows it under the name while the phone rings.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// A call with pictures.
    pub fn video(mut self) -> Self {
        self.is_video = true;
        self
    }

    /// Where the app opens when the user answers, such as `/calls/7`.
    pub fn link(mut self, link: impl Into<String>) -> Self {
        self.link = link.into();
        self
    }

    /// For a call that comes in: the app carries its sound itself, with
    /// [`CallSound`](crate::call_sound::CallSound). Then an answered call stays one of the system on iOS until you
    /// [`stop`](Ringing::stop) it, and works on a locked phone: the app runs and opens the `link` before anybody sees
    /// it. Without this the system forgets the call once the app is in front, since it would keep the microphone from
    /// a web view.
    pub fn own_sound(mut self) -> Self {
        self.own_sound = true;
        self
    }

    /// How long the phone rings, if nobody answers. Without it 30 seconds.
    pub fn seconds(mut self, seconds: u32) -> Self {
        self.seconds = seconds;
        self
    }

    /// The phone rings now. A call that rings already under the same `id` stays as it is.
    #[inline]
    pub fn ring(self) {
        Calls::ring(self).or(|| ()).run();
    }

    /// The user calls somebody. Say it before [`CallSound::start`](crate::call_sound::CallSound::start), which then
    /// waits until the system has turned the sound on. On iOS the call is on the lock screen from now on, and another
    /// one that comes in asks whether to end it: see [`RingEvent::Ended`] and [`RingEvent::Muted`]. It is for an app
    /// with `CallSound`: a web view would get no microphone. On Android `CallSound` shows a notification, and nothing
    /// else happens here.
    #[inline]
    pub fn call(self) {
        Calls::call(self.own_sound()).or(|| ()).run();
    }
}

impl Serialize for Ring {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Ring { id, name, text, is_video, own_sound, link, seconds } = self;
        json!({
            "id": id, "name": name, "text": text, "is_video": is_video, "own_sound": own_sound, "link": link,
            "seconds": seconds,
        })
        .serialize(serializer)
    }
}

impl Ring {
    pub(crate) fn answer(&self) -> String {
        json!({ "do": "ring", "ring": self }).to_string()
    }
}
