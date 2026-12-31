//! Calls that ring like those of the phone itself.

use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::notifications::PushToken;

/// The phone rings for a call that comes in through the app. On iOS it is a call of the system
/// (CallKit), on Android a screen over the lock screen and a notification of a call.
///
/// Calls usually begin with [`Notifications::on_wake`](crate::Notifications::on_wake), which can answer
/// with [`Wake::Ring`](crate::notifications::Wake::Ring).
#[native_module(ios = "UxideRinging", android = "dev.uxide.Ringing")]
pub trait Ringing {
    /// Rings now. A call that rings already under the same `id` stays as it is.
    #[inline]
    fn ring(ring: Ring);
    /// The call is over, or somebody has taken it on another device: it stops ringing, and the system
    /// forgets it. Call it at the end of an answered call too.
    #[inline]
    fn stop(id: String);
    #[inline]
    fn tokens() -> Events<PushToken>;
}

impl Ringing {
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
            Ringing::tokens().or_nothing().each(run);
        }
    }
}

/// What happens to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingEvent {
    /// It begins to ring. See whether the caller still waits, and [`stop`](Ringing::stop) it when not.
    Rings,
    Answered,
    Declined,
    /// The user has ended an answered call in the screen of the system.
    Ended,
}

/// A call that comes in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ring {
    /// Whatever tells your calls apart.
    pub id: String,
    /// Who calls.
    pub name: String,
    /// What it is, such as "Snug video call".
    pub text: String,
    pub is_video: bool,
    /// Where the app opens when the user answers, such as `/calls/7`.
    pub link: String,
    /// How long it rings.
    pub seconds: u32,
}

impl Serialize for Ring {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Ring { id, name, text, is_video, link, seconds } = self;
        json!({ "id": id, "name": name, "text": text, "is_video": is_video, "link": link, "seconds": seconds })
            .serialize(serializer)
    }
}

impl Ring {
    pub(crate) fn answer(&self) -> String {
        json!({ "do": "ring", "ring": self }).to_string()
    }
}
