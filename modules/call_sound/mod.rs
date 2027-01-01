//! The sound of a call that the app makes itself: [`CallSound`].

use std::rc::Rc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::reactive::{Signal, permanent_signal};
use crate::tasks::{Reply, reply};

#[native_module(ios = "UxideCallSound", android = "dev.uxide.CallSound")]
trait Sound {
    fn start(title: String) -> Result<Value, String>;
    fn speaker(on: bool) -> ();
    fn choose(id: String) -> ();
    /// Now, and whenever something is connected, taken away or chosen.
    fn outputs() -> Events<Outputs>;
    fn stop() -> ();
}

/// Where the sound of a call can go.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Output {
    id: String,
    pub kind: OutputKind,
    /// What a connected device calls itself, such as "Ada's AirPods". Empty for the ear and the loudspeaker: your
    /// app has its own words for them.
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputKind {
    /// Only who holds the phone at the ear hears the call. Tablets have none.
    Ear,
    /// Everybody in the room hears it.
    Speaker,
    /// Headphones with a cable, also those for USB.
    Wired,
    Bluetooth,
    /// CarPlay. A car that is connected in another way is one of `Bluetooth`.
    Car,
}

impl OutputKind {
    const NAMES: [(OutputKind, &str); 5] = [
        (OutputKind::Ear, "Ear"),
        (OutputKind::Speaker, "Speaker"),
        (OutputKind::Wired, "Wired"),
        (OutputKind::Bluetooth, "Bluetooth"),
        (OutputKind::Car, "Car"),
    ];
}

impl Output {
    /// For a test: what the phone has.
    pub fn new(id: impl Into<String>, kind: OutputKind, name: impl Into<String>) -> Self {
        Output { id: id.into(), kind, name: name.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Outputs {
    all: Vec<Output>,
    /// The id of the one in use.
    now: String,
}

impl Serialize for Output {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        json!({ "id": self.id, "kind": format!("{:?}", self.kind), "name": self.name }).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Outputs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let output = |one: &Value| {
            let (kind, _) = OutputKind::NAMES.iter().find(|(_, name)| one["kind"] == **name)?;
            Some(Output { id: text(&one["id"]), kind: *kind, name: text(&one["name"]) })
        };
        let all = value["all"].as_array().into_iter().flatten().filter_map(output).collect();
        Ok(Outputs { all, now: text(&value["now"]) })
    }
}

thread_local! {
    /// A phone has one sound, whoever holds the call.
    static OUTPUTS: std::cell::OnceCell<Signal<Outputs>> = const { std::cell::OnceCell::new() };
}

fn known() -> Signal<Outputs> {
    OUTPUTS.with(|cell| *cell.get_or_init(|| permanent_signal(Outputs::default())))
}

/// With what ends the listening.
struct Running(Option<Box<dyn FnOnce()>>);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(cancel) = self.0.take() {
            cancel();
        }
        // The platform may be gone when the app closes.
        if crate::platform::try_platform().is_some() {
            Sound::stop().or(|| ()).run();
            known().set(Outputs::default());
        }
    }
}

/// A phone in a call: the microphone is free for the library that carries the sound, such as WebRTC,
/// the echo is taken out, and the call goes on while the app is behind or the screen is off.
/// Made by [`CallSound::start`]. When nothing holds it any more, all is as before.
///
/// This opens no microphone and plays nothing itself. A phone has one sound, so where it goes is asked and said
/// without the call at hand: [`CallSound::output`], [`CallSound::choose`].
#[derive(Clone)]
pub struct CallSound(#[allow(dead_code)] Rc<Running>);

impl CallSound {
    /// Begins a call, before the library opens the microphone. It asks for the permission, and fails
    /// with a reason without it. `title` is who the user talks to: on Android it stands in the
    /// notification that a call needs.
    ///
    /// ```
    /// use uxide::call_sound::CallSound;
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Call(name: String) -> impl IntoView {
    ///     let sound = signal(None::<CallSound>);
    ///     let speaker = signal(false);
    ///     spawn(async move { sound.set(CallSound::start(&name).await.ok()) });
    ///     effect(move || CallSound::speaker(speaker.get()));
    ///     ux! { Switch { value: speaker, label: "Speaker" } }
    /// }
    /// # let app = uxide::headless::Headless::mount(|| ux! { Call { name: "Ola" } });
    /// # app.reply_native("Sound.start", serde_json::Value::Null);
    /// # assert!(app.native_calls().iter().any(|call| call.starts_with("Sound.speaker(")));
    /// ```
    ///
    /// iOS wants `NSMicrophoneUsageDescription` under `[ios.info]` in `uxide.toml`.
    pub fn start(title: &str) -> Reply<Result<Self, String>> {
        let title = title.to_string();
        reply(move |done| {
            Sound::start(title).or(|| Err("Calls work on iOS and Android".into())).then(move |answer| {
                done(answer.map(|_| {
                    known().set(Outputs::default());
                    let cancel = Sound::outputs().or_nothing().listen(|now| known().set(now));
                    Self(Rc::new(Running(Some(cancel))))
                }))
            });
        })
    }

    /// Whether everybody in the room hears the call. Without it the system decides: headphones if there are some,
    /// or else the ear. For an app with a single button; one with a list takes [`choose`](Self::choose).
    pub fn speaker(on: bool) {
        Sound::speaker(on).or(|| ()).run();
    }

    /// Where the sound can go now. It is reactive: headphones that are connected during the call come into it.
    ///
    /// ```
    /// use uxide::call_sound::{CallSound, Output, OutputKind};
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Places() -> impl IntoView {
    ///     let name = |output: &Output| match output.kind {
    ///         OutputKind::Ear => "Phone".to_string(),
    ///         OutputKind::Speaker => "Speaker".to_string(),
    ///         _ => output.name.clone(),
    ///     };
    ///     ux! {
    ///         View {
    ///             for output in CallSound::outputs() {
    ///                 Button { text: name(&output), on_click: move || CallSound::choose(&output) }
    ///             }
    ///         }
    ///     }
    /// }
    /// # let app = uxide::headless::Headless::mount(Places);
    /// # assert!(app.buttons().is_empty());
    /// ```
    pub fn outputs() -> Vec<Output> {
        known().with(|known| known.all.clone())
    }

    /// Where the sound goes now, also after somebody has taken the headphones out or has chosen another place in the
    /// Control Center. It is reactive. `None` only in the first moment of a call.
    pub fn output() -> Option<Output> {
        known().with(|known| known.all.iter().find(|output| output.id == known.now).cloned())
    }

    /// Sends the sound to one of [`outputs`](Self::outputs). [`output`](Self::output) changes once the system has done
    /// it, which takes a second or two with Bluetooth. One that is gone meanwhile changes nothing.
    pub fn choose(output: &Output) {
        Sound::choose(output.id.clone()).or(|| ()).run();
    }
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn a_call_that_nobody_holds_ends() {
        let app = Headless::mount(|| {
            let sound = signal(None);
            ux! {
                View {
                    Button { on_click: async move || sound.set(super::CallSound::start("Ola").await.ok()), "Call" }
                    Button { on_click: move || sound.set(None), "Hang up" }
                }
            }
        });
        let stops = || app.native_calls().iter().filter(|call| call.starts_with("Sound.stop")).count();
        app.click("Call");
        app.reply_native("Sound.start", serde_json::Value::Null);
        assert_eq!(stops(), 0);
        app.click("Hang up");
        assert_eq!(stops(), 1);
    }

    #[test]
    fn the_places_for_the_sound_follow_the_phone() {
        use super::{CallSound, Output, OutputKind};
        let held = signal(None::<CallSound>);
        let app = Headless::mount(move || {
            spawn(async move { held.set(CallSound::start("Ola").await.ok()) });
            let now = move || CallSound::output().map(|now| format!("{:?} {}", now.kind, now.name));
            ux! { Text { text: move || now().unwrap_or("nowhere".into()) } }
        });
        app.reply_native("Sound.start", serde_json::Value::Null);
        assert_eq!(app.texts(), ["nowhere"]);
        let ear = Output::new("ear", OutputKind::Ear, "");
        let buds = Output::new("7", OutputKind::Bluetooth, "Ada's buds");
        app.reply_native("Sound.outputs", serde_json::json!({ "all": [ear, buds], "now": "7" }));
        assert_eq!(app.texts(), ["Bluetooth Ada's buds"]);
        CallSound::choose(&CallSound::outputs()[0]);
        assert!(app.native_calls().contains(&r#"Sound.choose({"id":"ear"})"#.to_string()));
        app.reply_native("Sound.outputs", serde_json::json!({ "all": [ear], "now": "ear" }));
        assert_eq!(app.texts(), ["Ear "]);
        held.set(None);
        assert_eq!(app.texts(), ["nowhere"]);
    }
}
