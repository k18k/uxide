//! Recording from the microphone.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::Value;
use uxide_macros::native_module;

use crate::files::PickedFile;
use crate::tasks::{Reply, reply};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideRecorder", android = "dev.uxide.Recorder", web = "UxideRecorder", gtk = gtk, windows = windows, mac)]
trait Recorder {
    fn start() -> Result<(), String>;
    /// With `keep` it answers with the file.
    fn stop(keep: bool) -> Result<Value, String>;
}

struct Running(Cell<bool>);

impl Drop for Running {
    fn drop(&mut self) {
        // The platform may be gone when the app closes.
        if self.0.get() && crate::platform::try_platform().is_some() {
            Recorder::stop(false).run();
        }
    }
}

/// A recording that runs. Made by [`record_audio`]. When nothing holds it any
/// more, such as after its screen has closed, it stops and is thrown away.
#[derive(Clone)]
pub struct Recording(Rc<Running>);

impl Recording {
    /// Ends it and gives the file: M4A on phones, WebM or MP4 in browsers. It lives
    /// as long as the app runs, so send it to a server or keep a copy.
    pub fn stop(&self) -> Reply<Result<PickedFile, String>> {
        let is_running = self.0.0.replace(false);
        reply(move |done| {
            if !is_running {
                return done(Err("The recording has ended already".to_string()));
            }
            Recorder::stop(true).then(move |answer| done(answer.map(|file| PickedFile::from_answer(&file))));
        })
    }

    /// Ends it and throws it away.
    pub fn cancel(&self) {
        if self.0.0.replace(false) {
            Recorder::stop(false).run();
        }
    }
}

/// Starts to record from the microphone. It asks for the permission, and fails
/// with a reason without it.
///
/// ```
/// use uxide::prelude::*;
/// use uxide::recording::Recording;
///
/// #[component]
/// fn Memo(file: Signal<Option<PickedFile>>) -> impl IntoView {
///     let running = signal(None::<Recording>);
///     let failed = move |reason: String| alert("No recording", &reason);
///     ux! {
///         if running.with(|running| running.is_some()) {
///             Button {
///                 on_click: async move || {
///                     let Some(recording) = running.get() else { return };
///                     running.set(None);
///                     match recording.stop().await {
///                         Ok(memo) => file.set(Some(memo)), // play it, or send it
///                         Err(reason) => failed(reason),
///                     }
///                 },
///                 "Stop"
///             }
///         } else {
///             Button {
///                 on_click: async move || match record_audio().await {
///                     Ok(recording) => running.set(Some(recording)),
///                     Err(reason) => failed(reason),
///                 },
///                 "Record"
///             }
///         }
///     }
/// }
/// # let file = signal(None);
/// # let app = uxide::headless::Headless::mount(move || ux! { Memo { file: file } });
/// # app.click("Record");
/// # app.reply_native("Recorder.start", ());
/// # app.click("Stop");
/// # app.reply_native("Recorder.stop", serde_json::json!({ "url": "file:///a.m4a", "name": "recording.m4a", "mime": "audio/mp4", "size": 9 }));
/// # assert_eq!(file.get().unwrap().name, "recording.m4a");
/// ```
///
/// iOS wants `NSMicrophoneUsageDescription` under `[ios.info]` in `uxide.toml`.
/// One recording runs at a time, and only while the app is in front.
pub fn record_audio() -> Reply<Result<Recording, String>> {
    reply(|done| {
        Recorder::start().then(move |answer| done(answer.map(|()| Recording(Rc::new(Running(Cell::new(true)))))));
    })
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn a_recording_that_nobody_holds_is_thrown_away() {
        let app = Headless::mount(|| {
            let running = signal(None);
            ux! {
                View {
                    Button { on_click: async move || running.set(record_audio().await.ok()), "Record" }
                    Button { on_click: move || running.set(None), "Leave" }
                }
            }
        });
        app.click("Record");
        app.reply_native("Recorder.start", ());
        app.click("Leave");
        assert_eq!(app.native_calls(), ["Recorder.start({})", r#"Recorder.stop({"keep":false})"#]);
    }
}
