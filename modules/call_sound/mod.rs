//! The sound of a call that the app makes itself: [`CallSound`].

use std::rc::Rc;

use serde_json::Value;
use uxide_macros::native_module;

use crate::tasks::{Reply, reply};

#[native_module(ios = "UxideCallSound", android = "dev.uxide.CallSound")]
trait Sound {
    fn start(title: String) -> Result<Value, String>;
    fn speaker(on: bool) -> ();
    fn stop() -> ();
}

struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        // The platform may be gone when the app closes.
        if crate::platform::try_platform().is_some() {
            Sound::stop().or(|| ()).run();
        }
    }
}

/// A phone in a call: the microphone is free for the library that carries the sound, such as WebRTC,
/// the echo is taken out, and the call goes on while the app is behind or the screen is off.
/// Made by [`CallSound::start`]. When nothing holds it any more, all is as before.
///
/// This opens no microphone and plays nothing itself.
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
    ///     effect(move || {
    ///         if let Some(sound) = sound.get() {
    ///             sound.speaker(speaker.get());
    ///         }
    ///     });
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
            Sound::start(title)
                .or(|| Err("Calls work on iOS and Android".into()))
                .then(move |answer| done(answer.map(|_| Self(Rc::new(Running)))));
        })
    }

    /// Whether everybody in the room hears the call, or only who holds the phone at the ear. The
    /// second one without it. Headphones win until the user asks for the loudspeaker.
    pub fn speaker(&self, on: bool) {
        Sound::speaker(on).or(|| ()).run();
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
}
