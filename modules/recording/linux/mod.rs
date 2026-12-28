//! Records with GStreamer: Opus in a WebM file, as browsers do.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use uxide::linux::gtk4;

use gtk4::{gio, glib, prelude::*};
use serde_json::{Value, json};

use crate::linux::gstreamer::{Pipeline, quoted};
use crate::module::Reply;
use crate::platform::guard;

thread_local! {
    static RUNNING: RefCell<Option<(Pipeline, PathBuf)>> = const { RefCell::new(None) };
}

/// Looks again and again until `look` has an answer.
fn wait(look: impl Fn(u32) -> bool + 'static) {
    let count = std::cell::Cell::new(0);
    glib::timeout_add_local(Duration::from_millis(20), move || {
        count.set(count.get() + 1);
        let mut is_done = true;
        guard(|| is_done = look(count.get()));
        if is_done { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
    });
}

pub(super) fn start(reply: Reply<Result<(), String>>) {
    if RUNNING.with_borrow(Option::is_some) {
        return reply(Err("Another recording is running".to_string()));
    }
    let folder = glib::user_cache_dir().join(crate::app_info().id).join("recordings");
    if let Err(error) = std::fs::create_dir_all(&folder) {
        return reply(Err(error.to_string()));
    }
    let file = folder.join(format!("recording-{}.webm", glib::real_time()));
    let source = std::env::var("UXIDE_MICROPHONE").unwrap_or_else(|_| "autoaudiosrc".to_string());
    let description = format!(
        "{source} ! audioconvert ! audioresample ! opusenc ! webmmux ! filesink location={}",
        quoted(&file.display().to_string())
    );
    let pipeline = match Pipeline::new(&description) {
        Ok(pipeline) => pipeline,
        Err(reason) => return reply(Err(reason)),
    };
    pipeline.play();
    RUNNING.set(Some((pipeline, file)));
    // A computer without a microphone says so in a moment.
    wait(move |count| {
        let answer = RUNNING.with_borrow_mut(|running| {
            let Some((pipeline, _)) = running else {
                return Some(Err("The recording has ended already".to_string()));
            };
            if let Some(reason) = pipeline.error() {
                *running = None;
                return Some(Err(reason));
            }
            let is_running = pipeline.position().is_some_and(|position| position > 0.0) || count > 100;
            is_running.then_some(Ok(()))
        });
        let is_done = answer.is_some();
        // Only now, because the app may ask for the next thing at once.
        answer.into_iter().for_each(|answer| reply(answer));
        is_done
    });
}

pub(super) fn stop(keep: bool, reply: Reply<Result<Value, String>>) {
    let Some((pipeline, file)) = RUNNING.take() else {
        return reply(Err("The recording has ended already".to_string()));
    };
    if !keep {
        drop(pipeline);
        let _ = std::fs::remove_file(file);
        return reply(Ok(Value::Null));
    }
    pipeline.finish();
    let pipeline = Rc::new(pipeline);
    wait(move |count| {
        if let Some(reason) = pipeline.error() {
            reply(Err(reason));
            return true;
        }
        let is_whole = pipeline.has_ended();
        if !is_whole && count < 250 {
            return false;
        }
        reply(match std::fs::metadata(&file) {
            Ok(about) if is_whole => Ok(json!({
                "url": gio::File::for_path(&file).uri().as_str(), "name": "recording.webm",
                "mime": "audio/webm", "size": about.len(),
            })),
            _ => Err("The recording did not come to its end".to_string()),
        });
        true
    });
}
