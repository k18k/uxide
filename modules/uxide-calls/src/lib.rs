#![doc = include_str!("../README.md")]

use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uxide::WebPage;
use uxide::prelude::*;

/// A server that helps two devices to find each other.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IceServer {
    urls: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    credential: Option<String>,
}

impl IceServer {
    /// A STUN server, such as `stun:stun.example.com`: it tells a device its
    /// address in the internet.
    pub fn new(url: impl Into<String>) -> Self {
        IceServer { urls: url.into(), username: None, credential: None }
    }

    /// A TURN server, such as `turn:turn.example.com`: it carries the call where
    /// the two networks do not let them meet.
    pub fn with_login(url: impl Into<String>, name: impl Into<String>, password: impl Into<String>) -> Self {
        IceServer { urls: url.into(), username: Some(name.into()), credential: Some(password.into()) }
    }
}

/// A message for the other side of the call. The app carries it there, by
/// whatever way the two already talk; what is in it does not matter to the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CallSignal(Value);

impl CallSignal {
    /// Whether somebody calls. Answer with [`Call::answer`], or refuse with
    /// [`Call::refuse`].
    pub fn is_offer(&self) -> bool {
        self.0["description"]["type"] == "offer"
    }

    /// Whether the caller wants to show a picture.
    pub fn is_video(&self) -> bool {
        self.0["video"] == true
    }

    /// Whether the other side ended the call, also before it was answered.
    pub fn is_goodbye(&self) -> bool {
        self.0["bye"] == true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Voice,
    Video,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum CallState {
    #[default]
    Idle,
    /// Waiting for the other side, or for the connection.
    Connecting,
    /// Both can hear each other, as far as this side has a microphone.
    Connected {
        microphone: bool,
        camera: bool,
    },
    Ended(Ended),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Ended {
    HungUp,
    ByOther,
    /// The connection broke.
    Lost,
    Failed(String),
}

/// What the page that makes the call says. Tests play it, with
/// `app.web_message(&PageEvent::Ready.text())`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PageEvent {
    Ready,
    Signal(CallSignal),
    Connected { microphone: bool, camera: bool },
    Ended(Ended),
}

impl PageEvent {
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

type Send = Rc<dyn Fn(CallSignal)>;

/// One line for calls, for one call at a time. Copy it freely.
#[derive(Clone, Copy)]
pub struct Call {
    page: WebPage,
    servers: Signal<Vec<IceServer>>,
    state: Signal<CallState>,
    send: Signal<Option<Send>>,
    ready: Signal<bool>,
    /// What to tell the page once it is there.
    waiting: Signal<Vec<String>>,
}

impl Call {
    /// `send` carries messages to the other side, where [`Call::receive`] takes
    /// them. Without `servers` a call works in one network only.
    #[track_caller]
    pub fn new(servers: impl Into<Vec<IceServer>>, send: impl Fn(CallSignal) + 'static) -> Call {
        let send: Send = Rc::new(send);
        Call {
            page: web_page(),
            servers: signal(servers.into()),
            state: signal(CallState::Idle),
            send: signal(Some(send)),
            ready: signal(false),
            waiting: signal(Vec::new()),
        }
    }

    /// Follows the call when it is read in a text or a condition.
    pub fn state(&self) -> CallState {
        self.state.get()
    }

    /// Calls the other side.
    pub fn start(&self, media: Media) {
        self.state.set(CallState::Connecting);
        self.tell(json!({ "start": { "servers": self.servers.get_untracked(), "video": media == Media::Video } }));
    }

    /// Takes the call that a signal with [`is_offer`](CallSignal::is_offer) is about.
    pub fn answer(&self, offer: CallSignal, media: Media) {
        self.state.set(CallState::Connecting);
        let video = media == Media::Video;
        self.tell(json!({ "answer": { "servers": self.servers.get_untracked(), "video": video, "offer": offer } }));
    }

    /// Tells a caller that nobody answers.
    pub fn refuse(&self) {
        self.tell(json!({ "hang_up": null }));
        self.send(CallSignal(json!({ "bye": true })));
    }

    /// Hands over every signal of the other side but an offer, also before the
    /// call is answered.
    pub fn receive(&self, signal: CallSignal) {
        self.tell(json!({ "signal": signal }));
    }

    pub fn microphone(&self, on: bool) {
        self.tell(json!({ "microphone": on }));
    }

    pub fn camera(&self, on: bool) {
        self.tell(json!({ "camera": on }));
    }

    pub fn hang_up(&self) {
        self.tell(json!({ "hang_up": null }));
    }

    fn send(&self, signal: CallSignal) {
        if let Some(send) = self.send.get_untracked() {
            send(signal);
        }
    }

    fn tell(&self, message: Value) {
        let message = message.to_string();
        if self.ready.get_untracked() { self.page.post(&message) } else { self.waiting.update(|all| all.push(message)) }
    }

    fn hear(&self, text: &str) {
        match serde_json::from_str(text) {
            Ok(PageEvent::Ready) => {
                self.ready.set(true);
                let waiting = self.waiting.get_untracked();
                self.waiting.set(Vec::new());
                waiting.iter().for_each(|message| self.page.post(message));
            }
            Ok(PageEvent::Signal(signal)) => self.send(signal),
            Ok(PageEvent::Connected { microphone, camera }) => {
                self.state.set(CallState::Connected { microphone, camera });
            }
            Ok(PageEvent::Ended(reason)) => self.state.set(CallState::Ended(reason)),
            Err(_) => {}
        }
    }
}

/// The picture of the other side, with the own one in a corner. The call runs in
/// it, so it must be on the screen for a call without pictures too. It fills the
/// container around it.
#[component]
pub fn CallPicture(call: Call) -> impl IntoView {
    ux! {
        WebView {
            grow: 1,
            page: call.page,
            html: include_str!("page.html"),
            media: true,
            on_message: move |text: String| call.hear(&text),
        }
    }
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::*;

    #[test]
    fn a_call_goes_from_the_offer_to_the_end() {
        let app = Headless::mount(|| {
            let sent = signal(Vec::new());
            let call = Call::new([], move |signal| sent.update(|all: &mut Vec<CallSignal>| all.push(signal)));
            ux! {
                View {
                    CallPicture { call }
                    Button { on_click: move || call.start(Media::Video), "Call" }
                    Button { on_click: move || call.hang_up(), "Hang up" }
                    Text { text: move || format!("{:?}", call.state()) }
                    Text { text: move || format!("{}", sent.get().iter().filter(|signal| signal.is_offer()).count()) }
                }
            }
        });
        // Nothing gets lost before the page is there.
        app.click("Call");
        assert!(app.native_calls().is_empty());
        app.web_message(&PageEvent::Ready.text());
        assert!(app.native_calls()[0].contains("start"));

        let offer = CallSignal(json!({ "description": { "type": "offer", "sdp": "" }, "video": true }));
        app.web_message(&PageEvent::Signal(offer).text());
        assert_eq!(app.texts(), ["Connecting", "1"]);
        app.web_message(&PageEvent::Connected { microphone: true, camera: false }.text());
        assert_eq!(app.texts()[0], "Connected { microphone: true, camera: false }");
        app.click("Hang up");
        app.web_message(r#"{"Ended":"HungUp"}"#);
        assert_eq!(app.texts()[0], "Ended(HungUp)");
    }
}
