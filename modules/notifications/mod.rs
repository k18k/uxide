//! Notifications: those that the app shows by itself, and messages that a server
//! sends.

use std::collections::BTreeMap;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::module::Call;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Notifications, also when the app is closed. The app shows its own with a
/// [`Notification`], or a server sends them after [`register`](Self::register).
///
/// The permission Android needs for it is added by itself.
#[native_module(ios = "UxideNotifications", android = "dev.uxide.Notifications", gtk = gtk, windows = windows, mac)]
pub trait Notifications {
    /// Asks the user, unless they have answered before. Returns whether the
    /// app may show notifications.
    fn ask() -> bool;
    /// Removes a notification that is shown or still to come.
    fn cancel(id: String);
}

/// The native half of [`Notification::show`], for one without buttons.
#[native_module(ios = "UxideNotifications", android = "dev.uxide.Notifications", gtk = gtk, windows = windows, mac)]
pub trait Notifying {
    fn show(id: String, title: String, text: String, seconds: u32, link: Option<String>);
}

/// The native half of [`Notifications::badge`].
#[native_module(ios = "UxideBadge", android = "dev.uxide.Badge", web = "UxideBadge", mac)]
pub trait Badge {
    #[inline]
    fn set(count: u32);
}

/// The native half of [`Notifications::register`] and what belongs to it, under
/// the name that tests and messages show.
#[native_module(ios = "UxidePush", android = "dev.uxide.Push", web = "UxidePush", mac)]
pub trait Push {
    #[inline]
    fn register() -> Result<PushToken, String>;
    #[inline]
    fn unregister() -> Result<(), String>;
    #[inline]
    fn tokens() -> Events<PushToken>;
    #[inline]
    fn messages() -> Events<PushMessage>;
    /// The message that is being handed over is not shown.
    #[inline]
    fn quiet();
    /// Addresses to open, in a browser: a page that is there already does not
    /// load again for them.
    #[inline]
    fn links() -> Events<String>;
}

/// Opens what the user has tapped. On phones the app hears of it like of any
/// other link.
#[inline]
fn follow_links() {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    Push::links().each(|link| {
        crate::router::open_link(&link);
    });
}

/// Only for its name: an app that calls it gets what [`Notifications::on_wake`] needs.
#[native_module(ios = "UxideWaking", android = "dev.uxide.Waking")]
pub trait Waking {
    #[inline]
    fn ready();
}

/// Shows a notification with buttons. Apart, so that only an app with buttons has what they need.
#[native_module(ios = "UxideButtons", android = "dev.uxide.Buttons")]
pub trait Buttons {
    #[inline]
    fn show(notification: Notification);
}

/// Only for its name: an app that calls it gets what [`Notifications::on_button`] needs.
#[native_module(ios = "UxidePressed", android = "dev.uxide.Pressing")]
pub trait Pressing {
    #[inline]
    fn ready();
}

/// What the user gets to see, from the app itself with [`show`](Self::show) or in the place of a message with
/// [`Wake::Show`].
///
/// ```
/// use uxide::prelude::*;
/// # let app = uxide::headless::Headless::mount(|| "");
/// # Notifications::on_button(async |_| ());
///
/// Notification::new("chat-7", "Ada", "Are you there?")
///     .link("/chats/7")
///     .reply("answer", "Answer")
///     .button("read", "Mark as read")
///     .show();
/// # assert!(app.native_calls().iter().any(|call| call.starts_with("Buttons.show")));
/// # assert!(app.errors().is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    id: String,
    title: String,
    text: String,
    link: Option<String>,
    seconds: u32,
    buttons: Vec<Button>,
    with_buttons: WithButtons,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Button {
    id: String,
    label: String,
    is_reply: bool,
}

/// How one with buttons is shown. Only [`Notification::button`] and [`Notification::reply`] name that code, so it
/// is not in an app without them.
#[derive(Clone, Copy)]
struct WithButtons(Option<fn(Notification)>);

impl PartialEq for WithButtons {
    fn eq(&self, other: &Self) -> bool {
        self.0.is_some() == other.0.is_some()
    }
}

impl Eq for WithButtons {}

impl std::fmt::Debug for WithButtons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.is_some())
    }
}

impl Notification {
    /// One with the same `id` is replaced.
    pub fn new(id: impl Into<String>, title: impl Into<String>, text: impl Into<String>) -> Self {
        Notification {
            id: id.into(),
            title: title.into(),
            text: text.into(),
            link: None,
            seconds: 0,
            buttons: Vec::new(),
            with_buttons: WithButtons(None),
        }
    }

    /// Where a tap opens the app, an address like `/orders/7` (see [`crate::routes`]).
    pub fn link(mut self, address: impl Into<String>) -> Self {
        self.link = Some(address.into());
        self
    }

    /// Shows it in so many seconds and not at once. It comes also when the app is closed by then. In
    /// [`Wake::Show`] it changes nothing.
    pub fn after(mut self, seconds: u32) -> Self {
        self.seconds = seconds;
        self
    }

    /// A button under the text. A press goes to [`Notifications::on_button`] with this `id`, without opening the
    /// app, and takes the notification away. Android shows three of them.
    #[inline]
    pub fn button(self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.with(Button { id: id.into(), label: label.into(), is_reply: false })
    }

    /// Like [`button`](Self::button), but it asks for a text first, which comes along.
    #[inline]
    pub fn reply(self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.with(Button { id: id.into(), label: label.into(), is_reply: true })
    }

    #[inline]
    fn with(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self.with_buttons = WithButtons(Some(|notification| {
            if cfg!(debug_assertions)
                && !crate::wake::hears("button")
                && let Some(platform) = crate::platform::try_platform()
            {
                platform.show_error(
                    "A notification has buttons, and nobody hears of them: call `Notifications::on_button` in the \
                     function with `#[uxide::wake]`.",
                );
            }
            let plain = notification.clone();
            Buttons::show(notification).otherwise(move || plain.show_plain()).run();
        }));
        self
    }

    /// Shows it. The user has to allow that first, see [`Notifications::ask`]. On Linux, Windows and the Mac it has
    /// no buttons.
    #[inline]
    pub fn show(self) {
        match self.with_buttons.0 {
            Some(show) => show(self),
            None => self.show_plain(),
        }
    }

    #[inline]
    fn show_plain(self) {
        Notifying::show(self.id, self.title, self.text, self.seconds, self.link).or(|| ()).run();
    }

    fn json(&self) -> Value {
        let button =
            |Button { id, label, is_reply }: &Button| json!({ "id": id, "label": label, "is_reply": is_reply });
        let Notification { id, title, text, link, seconds, buttons, .. } = self;
        let (link, buttons): (_, Vec<_>) = (link.as_deref().unwrap_or_default(), buttons.iter().map(button).collect());
        json!({ "id": id, "title": title, "text": text, "link": link, "seconds": seconds, "buttons": buttons })
    }
}

impl Serialize for Notification {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.json().serialize(serializer)
    }
}

/// A button of a notification that the user has pressed; see [`Notifications::on_button`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pressed {
    /// The one of the notification.
    pub id: String,
    /// The one of the button.
    pub button: String,
    /// What the user has written, for a [`reply`](Notification::reply).
    pub text: String,
    /// The one of the notification.
    pub link: Option<String>,
}

/// What happens with a message of a server that came while nobody looked at the app; see
/// [`Notifications::on_wake`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wake {
    /// The system shows it as the server has sent it.
    AsSent,
    /// Nobody sees anything. iOS shows it as it was sent, unless Apple has allowed the app to hide messages.
    Quiet,
    /// This is shown instead.
    Show(Notification),
    /// The phone rings.
    Ring(crate::ringing::Ring),
}

impl Wake {
    fn answer(&self) -> String {
        match self {
            Wake::AsSent => String::new(),
            Wake::Quiet => json!({ "do": "quiet" }).to_string(),
            Wake::Show(notification) => json!({ "do": "show", "notification": notification }).to_string(),
            Wake::Ring(ring) => ring.answer(),
        }
    }
}

// All of these are `#[inline]`: a debug build for iOS sees from the compiled
// code whether the app gets messages of a server, and must not find what nobody
// calls.
impl Notifications {
    /// Asks the user, unless they have answered before, and gets the token with
    /// which your server reaches this device. Call it when the user can see what
    /// the messages are for, and in a browser from a handler of a tap.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Order() -> impl IntoView {
    ///     let status = signal(String::new());
    ///     ux! {
    ///         View {
    ///             Button {
    ///                 on_click: async move || match Notifications::register().await {
    ///                     Ok(token) => status.set(format!("We will tell you, by {:?}", token.service)),
    ///                     Err(reason) => status.set(reason),
    ///                 },
    ///                 "Tell me when it arrives"
    ///             }
    ///             Text { text: status }
    ///         }
    ///     }
    /// }
    /// # use uxide::notifications::{PushService, PushToken};
    /// # let app = uxide::headless::Headless::mount(Order);
    /// # app.click("Tell me when it arrives");
    /// # app.reply_native("Push.register", PushToken::new(PushService::Firebase, "abc"));
    /// # assert_eq!(app.texts(), ["We will tell you, by Firebase"]);
    /// ```
    ///
    /// Send the token to your server in [`on_token`](Self::on_token), which hears
    /// of later ones too. The [guide] has the steps at Apple and in Firebase, and
    /// what the server sends.
    ///
    /// [guide]: https://docs.uxide.dev/guide/push.html
    #[inline]
    pub fn register() -> Call<Push, Result<PushToken, String>> {
        Push::register()
    }

    /// Runs with the token that the server needs: after
    /// [`register`](Self::register), once at every later start of the app, and
    /// when the system gives out another one. It never asks the user, and says
    /// nothing before the first `register`. Call it in the root component.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn App() -> impl IntoView {
    ///     Notifications::on_token(|token| {
    ///         Request::post("https://example.com/devices").json(&token).send(|_| {});
    ///     });
    ///     ux! { Text { "My orders" } }
    /// }
    /// # use uxide::notifications::{PushService, PushToken};
    /// # let app = uxide::headless::Headless::mount(App);
    /// # app.reply_native("Push.tokens", PushToken::new(PushService::Apple, "abc"));
    /// # assert_eq!(app.pending_requests(), ["https://example.com/devices"]);
    /// ```
    #[inline]
    pub fn on_token(run: impl Fn(PushToken) + 'static) {
        follow_links();
        // Where nothing can `register`, no token comes.
        Push::tokens().or_nothing().each(run);
    }

    /// Runs with every message that comes while the app is in front, and says
    /// whether the system shows it too, as it does without this. Of several
    /// that listen, one `false` is enough to keep it quiet.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Chat() -> impl IntoView {
    ///     Notifications::on_message(|message| {
    ///         invalidate("chat");
    ///         // The user is looking at this chat already.
    ///         message.link.as_deref() != Some("/chat")
    ///     });
    ///     ux! { Text { "Chat" } }
    /// }
    /// # use uxide::notifications::PushMessage;
    /// # let app = uxide::headless::Headless::mount(Chat);
    /// # assert!(!app.receive_push(&PushMessage { link: Some("/chat".into()), ..Default::default() }));
    /// # assert!(app.receive_push(&PushMessage { title: "Your order".into(), ..Default::default() }));
    /// ```
    ///
    /// It listens for as long as the screen that called it is there. Nothing runs
    /// for a message that comes while the app is behind or closed: the system
    /// shows it, and a tap opens the app at its `link`.
    #[inline]
    pub fn on_message(run: impl Fn(PushMessage) -> bool + 'static) {
        follow_links();
        Push::messages().or_nothing().each(move |message| {
            // The native side looks at it as soon as this returns.
            if !run(message) {
                Push::quiet().or(|| ()).run();
            }
        });
    }

    /// Runs for every message that comes while the app is behind or closed, and says what the user gets to
    /// see: for messages that are encrypted, or that only say where to look. Call it in the
    /// function marked [`#[uxide::wake]`](macro@crate::wake): the app may have no screen then, and no component
    /// has run.
    ///
    /// ```ignore
    /// #[uxide::wake]
    /// fn wake() {
    ///     Notifications::on_wake(async |message| match load(&message.data["order"]).await {
    ///         Ok(order) => Wake::Show(Notification::new(order.id, order.shop, "Your order is here").link("/orders")),
    ///         Err(_) => Wake::AsSent,
    ///     });
    /// }
    ///
    /// #[uxide::main]
    /// fn main() {
    ///     wake();
    ///     uxide::launch(App);
    /// }
    /// ```
    ///
    /// On iOS it runs in a small program inside of the app, and only for messages with `"mutable-content": 1`
    /// in `aps`. That program has the files of [`data_dir`](crate::data_dir) and the [`Secrets`](crate::Secrets) of
    /// the app, but no other modules and no memory to spare: about 24 MB.
    ///
    /// It has some 18 seconds. After that the message is shown as it was sent.
    #[inline]
    pub fn on_wake(run: impl AsyncFn(PushMessage) -> Wake + 'static) {
        let run = std::rc::Rc::new(run);
        crate::wake::hear("push", move |message, done| {
            let run = run.clone();
            crate::tasks::start(async move {
                let answer = match serde_json::from_str(&message) {
                    Ok(message) => run(message).await,
                    Err(_) => Wake::AsSent,
                };
                done(answer.answer());
            });
        });
        if crate::platform::try_platform().is_some() {
            Waking::ready().or(|| ()).run();
        }
    }

    /// Runs when the user presses a button of a [`Notification`], also while the app is closed. Call it in the
    /// function marked [`#[uxide::wake]`](macro@crate::wake): the app may have no screen then.
    ///
    /// ```ignore
    /// #[uxide::wake]
    /// fn wake() {
    ///     Notifications::on_button(async |pressed| match pressed.button.as_str() {
    ///         "answer" => send(&pressed.id, &pressed.text).await,
    ///         _ => mark_as_read(&pressed.id).await,
    ///     });
    /// }
    /// ```
    ///
    /// The systems give it some ten seconds. In a test [`Headless::press_notification`] does what the user does.
    ///
    /// [`Headless::press_notification`]: crate::headless::Headless::press_notification
    #[inline]
    pub fn on_button(run: impl AsyncFn(Pressed) + 'static) {
        let run = std::rc::Rc::new(run);
        crate::wake::hear("button", move |said, done| {
            let said: Value = serde_json::from_str(&said).unwrap_or_default();
            let text = |name: &str| said[name].as_str().unwrap_or_default().to_string();
            let pressed = Pressed {
                id: text("id"),
                button: text("button"),
                text: text("text"),
                link: Some(text("link")).filter(|link| !link.is_empty()),
            };
            let run = run.clone();
            crate::tasks::start(async move {
                run(pressed).await;
                done(String::new());
            });
        });
        if crate::platform::try_platform().is_some() {
            Pressing::ready().or(|| ()).run();
        }
    }

    /// Sets the number on the icon of the app; 0 takes it away. It stays when the app is closed, until the next
    /// call.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn App() -> impl IntoView {
    ///     let unread = signal(3u32);
    ///     effect(move || Notifications::badge(unread.get()));
    ///     ux! { Button { on_click: move || unread.set(0), "Mark all as read" } }
    /// }
    /// # let app = uxide::headless::Headless::mount(App);
    /// # app.click("Mark all as read");
    /// # assert_eq!(app.native_calls(), [r#"Badge.set({"count":3})"#, r#"Badge.set({"count":0})"#]);
    /// ```
    ///
    /// In [`on_wake`](Self::on_wake) it works too, before the answer, so the number is right while the app is closed.
    ///
    /// iOS shows it only if the user allows notifications, see [`ask`](Self::ask). On Android the number belongs to
    /// the notifications: it is there only while one is shown, and many phones have a dot in its place. In a browser
    /// the user must have installed the app. On Linux and Windows nothing happens.
    #[inline]
    pub fn badge(count: u32) {
        Badge::set(count).or(|| ()).run();
    }

    /// Gives the token back, as when the user signs out: messages to it do not
    /// arrive any more, and [`on_token`](Self::on_token) stays silent until the
    /// next [`register`](Self::register).
    #[inline]
    pub fn unregister() -> Call<Push, Result<(), String>> {
        Push::unregister()
    }
}

/// Who takes the message for a [`PushToken`] from your server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uxv::Uxv)]
pub enum PushService {
    /// The Apple Push Notification service, for apps from the App Store and
    /// TestFlight: `api.push.apple.com`.
    #[uxv(rename = "apns")]
    Apple,
    /// The same for apps that Xcode or `uxide run` has put on a device:
    /// `api.sandbox.push.apple.com`. The other one does not know their tokens.
    #[uxv(rename = "apns-sandbox")]
    AppleSandbox,
    /// Firebase Cloud Messaging, on Android.
    #[uxv(rename = "fcm")]
    Firebase,
    /// The Web Push service of the browser, whose address is in the token.
    #[uxv(rename = "web")]
    Web,
}

impl PushService {
    const NAMES: [(PushService, &str); 4] = [
        (PushService::Apple, "apns"),
        (PushService::AppleSandbox, "apns-sandbox"),
        (PushService::Firebase, "fcm"),
        (PushService::Web, "web"),
    ];

    /// How it is written for a server: `apns`, `apns-sandbox`, `fcm` or `web`.
    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|(service, _)| *service == self).map_or("", |(_, name)| name)
    }
}

/// The address of this app on this device; see [`Notifications::register`].
///
/// As JSON it is `{"service": "fcm", "token": "…"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uxv::Uxv)]
pub struct PushToken {
    pub service: PushService,
    /// As the service itself writes it: hexadecimal digits from Apple, the id of
    /// the installation from Firebase, and from a browser its subscription, which
    /// is JSON with `endpoint` and `keys`.
    pub token: String,
}

impl PushToken {
    pub fn new(service: PushService, token: impl Into<String>) -> Self {
        PushToken { service, token: token.into() }
    }
}

impl Serialize for PushToken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        json!({ "service": self.service.name(), "token": self.token }).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PushToken {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let service = PushService::NAMES.iter().find(|(_, name)| value["service"] == **name);
        let (service, _) = service.ok_or_else(|| D::Error::custom("a push token without a known `service`"))?;
        let token = value["token"].as_str().ok_or_else(|| D::Error::custom("a push token without `token`"))?;
        Ok(PushToken::new(*service, token))
    }
}

/// What a server has sent; see [`Notifications::on_message`].
#[derive(Debug, Clone, PartialEq, Eq, Default, uxv::Uxv)]
#[uxv(loose, default)]
pub struct PushMessage {
    pub title: String,
    pub text: String,
    /// Where a tap opens the app, such as `/orders/7`.
    pub link: Option<String>,
    /// What else the server has put beside `link`. All of it is text, since
    /// Firebase sends nothing else; a number that Apple has passed on is written
    /// as one.
    pub data: BTreeMap<String, String>,
}

impl Serialize for PushMessage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let PushMessage { title, text, link, data } = self;
        json!({ "title": title, "text": text, "link": link, "data": data }).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PushMessage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = |name: &str| value[name].as_str().unwrap_or_default().to_string();
        let written = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
        let data = value["data"].as_object().into_iter().flatten();
        Ok(PushMessage {
            title: text("title"),
            text: text("text"),
            link: Some(text("link")).filter(|link| !link.is_empty()),
            data: data.map(|(name, value)| (name.clone(), written(value))).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    // The compiler refuses it in an app for Linux or Windows, which has no such module.
    #[cfg(not(any(uxide_gtk, uxide_windows)))]
    #[test]
    fn a_token_reaches_whoever_asked_and_whoever_listens() {
        let (seen, answer) = (signal(Vec::new()), signal(None));
        let app = Headless::mount(move || {
            Notifications::on_token(move |token| seen.update(|seen: &mut Vec<_>| seen.push(token.token)));
            ux! { Button { on_click: move || Notifications::register().then(move |token| answer.set(Some(token))), "Tell me" } }
        });
        app.click("Tell me");
        assert_eq!(app.native_calls(), ["Push.tokens({})", "Push.register({})"]);
        app.reply_native("Push.register", PushToken::new(PushService::AppleSandbox, "ab12"));
        assert_eq!(answer.get(), Some(Ok(PushToken::new(PushService::AppleSandbox, "ab12"))));
        for token in ["ab12", "cd34"] {
            app.reply_native("Push.tokens", PushToken::new(PushService::AppleSandbox, token));
        }
        assert_eq!(seen.get(), ["ab12", "cd34"]);
    }

    // The compiler refuses it in an app for Linux, which has no such module.
    #[cfg(not(any(uxide_gtk, uxide_windows)))]
    #[test]
    fn a_refusal_is_an_error_to_show() {
        let answer = signal(String::new());
        let app = Headless::mount(move || {
            Notifications::register().then(move |token| answer.set(token.unwrap_err()));
            ""
        });
        app.fail_native("Push.register", "the user does not allow notifications");
        assert_eq!(answer.get(), "the user does not allow notifications");
        assert!(app.errors().is_empty());
    }

    #[test]
    fn a_message_is_shown_unless_a_screen_wants_it_quiet() {
        let quiet = signal(false);
        let app = Headless::mount(move || {
            Notifications::on_message(|_| true);
            ux! {
                if quiet.get() {
                    Quiet {}
                }
            }
        });
        let message = PushMessage { title: "Your order".into(), ..PushMessage::default() };
        assert!(app.receive_push(&message));
        quiet.set(true);
        assert!(!app.receive_push(&message));
        quiet.set(false);
        assert!(app.receive_push(&message));
    }

    #[component]
    fn Quiet() -> impl IntoView {
        Notifications::on_message(|_| false);
        ux! { Text { "Chat" } }
    }

    #[test]
    fn a_button_of_a_notification_reaches_the_app_with_what_the_user_wrote() {
        let app = Headless::mount(|| "");
        let chat = || Notification::new("chat-7", "Ada", "Are you there?").link("/chats/7").reply("answer", "Answer");
        crate::wake::forget("button");
        assert!(!app.press_notification("chat-7", "answer", "Yes"));
        chat().show();
        assert!(app.errors()[0].starts_with("A notification has buttons, and nobody hears of them"));
        let heard = signal(Vec::new());
        Notifications::on_button(async move |pressed| heard.update(|heard: &mut Vec<_>| heard.push(pressed)));
        chat().show();
        assert_eq!(app.errors().len(), 1);
        assert!(app.press_notification("chat-7", "answer", "Yes"));
        let pressed = Pressed { id: "chat-7".into(), button: "answer".into(), text: "Yes".into(), link: None };
        assert_eq!(heard.get(), [pressed]);
    }

    #[test]
    fn a_notification_without_buttons_is_the_plain_one() {
        let app = Headless::mount(|| "");
        Notification::new("a", "Your order", "In an hour").after(60).show();
        let plain = r#"Notifying.show({"id":"a","link":null,"seconds":60,"text":"In an hour","title":"Your order"})"#;
        assert_eq!(app.native_calls(), [plain]);
    }

    #[test]
    fn a_message_that_wakes_the_app_can_set_the_number_on_its_icon() {
        let app = Headless::mount(|| "");
        Notifications::on_wake(async |message| {
            Notifications::badge(message.data["unread"].parse().unwrap_or(0));
            Wake::Quiet
        });
        assert_eq!(woken("push", json!({ "data": { "unread": 2 } })), json!({ "do": "quiet" }));
        assert!(app.native_calls().contains(&r#"Badge.set({"count":2})"#.to_string()));
    }

    /// What the native side gets for a message, as when the app has no screen.
    fn woken(kind: &str, message: Value) -> Value {
        let (answer, seen) = (signal(None), signal(false));
        crate::wake::woken(&format!("{kind}\n{message}"), move |said| {
            answer.set(Some(said));
            seen.set(true);
        });
        assert!(seen.get(), "nobody has answered");
        serde_json::from_str(&answer.get().unwrap()).unwrap_or_default()
    }

    #[test]
    fn a_message_that_wakes_the_app_is_shown_in_its_words() {
        Notifications::on_wake(async |message| match message.data.get("order").map(String::as_str) {
            Some("7") => Wake::Show(
                Notification::new("7", "Bakery", "Your bread is here").link("/orders/7").button("thanks", "Thank you"),
            ),
            Some("8") => Wake::Quiet,
            _ => Wake::AsSent,
        });
        let message = |order: &str| json!({ "title": "News", "text": "", "data": { "order": order } });
        let shown = json!({
            "do": "show",
            "notification": {
                "id": "7", "title": "Bakery", "text": "Your bread is here", "link": "/orders/7", "seconds": 0,
                "buttons": [{ "id": "thanks", "label": "Thank you", "is_reply": false }],
            },
        });
        assert_eq!(woken("push", message("7")), shown);
        assert_eq!(woken("push", message("8")), json!({ "do": "quiet" }));
        assert_eq!(woken("push", message("9")), Value::Null);
        assert_eq!(woken("nobody listens", message("7")), Value::Null);
    }

    #[test]
    fn a_call_rings_and_the_app_hears_what_becomes_of_it() {
        use crate::ringing::{Ring, RingEvent, Ringing};
        let ring = Ring::new("a", "Ada").text("Video call").video().link("/calls/a");
        let sent = ring.clone();
        Notifications::on_wake(async move |_| Wake::Ring(sent.clone()));
        let written = json!({
            "id": "a", "name": "Ada", "text": "Video call", "is_video": true, "own_sound": false, "link": "/calls/a",
            "seconds": 30,
        });
        assert_eq!(woken("push", json!({})), json!({ "do": "ring", "ring": written }));
        let heard = signal(Vec::new());
        Ringing::on_event(async move |id, event| heard.update(|heard: &mut Vec<_>| heard.push((id, event))));
        for what in ["rings", "answered", "muted", "unmuted", "ended", "declined"] {
            woken("call", json!({ "id": "a", "what": what }));
        }
        let events = [
            RingEvent::Rings,
            RingEvent::Answered,
            RingEvent::Muted(true),
            RingEvent::Muted(false),
            RingEvent::Ended,
            RingEvent::Declined,
        ];
        assert_eq!(heard.get(), events.map(|event| ("a".to_string(), event)));
    }

    #[test]
    fn a_token_and_a_message_are_read_as_they_were_written() {
        for (service, name) in PushService::NAMES {
            let token = PushToken::new(service, "abc");
            let text = serde_json::to_string(&token).unwrap();
            assert_eq!(text, format!(r#"{{"service":"{name}","token":"abc"}}"#));
            assert_eq!(serde_json::from_str::<PushToken>(&text).unwrap(), token);
        }
        assert!(serde_json::from_str::<PushToken>(r#"{"service":"pigeon","token":"abc"}"#).is_err());
        let message: PushMessage =
            serde_json::from_str(r#"{"title":"Hi","link":"","data":{"count":3,"kind":"order"}}"#).unwrap();
        assert_eq!((message.title.as_str(), message.text.as_str(), message.link.as_deref()), ("Hi", "", None));
        assert_eq!((message.data["count"].as_str(), message.data["kind"].as_str()), ("3", "order"));
        assert_eq!(serde_json::from_str::<PushMessage>(&serde_json::to_string(&message).unwrap()).unwrap(), message);
    }
}
