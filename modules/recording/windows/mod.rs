//! Records with Windows: AAC in an MP4 file, as phones do.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use serde_json::{Value, json};
use windows_core::Interface;

use crate::module::Reply;
use crate::windows::bindings::{
    AudioEncodingQuality, IClosable, IStorageFile, MediaCapture, MediaCaptureInitializationSettings,
    MediaEncodingProfile, StorageFile, StreamingCaptureMode,
};
use crate::windows::net::{address_of, words_of};

thread_local! {
    static RUNNING: RefCell<Option<(MediaCapture, PathBuf)>> = const { RefCell::new(None) };
    static STARTS: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn start(reply: Reply<Result<(), String>>) {
    if STARTS.get() || RUNNING.with_borrow(Option::is_some) {
        return reply(Err("Another recording is running".to_string()));
    }
    STARTS.set(true);
    crate::tasks::start(async move {
        let started = begin().await;
        STARTS.set(false);
        reply(started.map(|running| {
            RUNNING.set(Some(running));
        }));
    });
}

async fn begin() -> Result<(MediaCapture, PathBuf), String> {
    let folder = crate::platform::platform().folder(crate::Folder::Cache).unwrap_or_else(std::env::temp_dir);
    // Windows wants its own strokes here.
    let path = folder.join("recordings").join(format!("recording-{}.m4a", crate::windows::random_name()));
    std::fs::create_dir_all(folder.join("recordings"))
        .and_then(|()| std::fs::File::create(&path))
        .map_err(|error| error.to_string())?;
    let started = async {
        let settings = MediaCaptureInitializationSettings::new()?;
        settings.SetStreamingCaptureMode(StreamingCaptureMode::Audio)?;
        let capture = MediaCapture::new()?;
        // A computer without a microphone says so here.
        capture.InitializeWithSettingsAsync(&settings)?.await?;
        let file: IStorageFile = StorageFile::GetFileFromPathAsync(&path.to_string_lossy())?.await?.cast()?;
        let kind = MediaEncodingProfile::CreateM4a(AudioEncodingQuality::Medium)?;
        capture.StartRecordToStorageFileAsync(&kind, &file)?.await?;
        Ok::<_, windows_core::Error>(capture)
    };
    match started.await {
        Ok(capture) => Ok((capture, path)),
        Err(error) => {
            let _ = std::fs::remove_file(path);
            Err(words_of(&error))
        }
    }
}

pub(super) fn stop(keep: bool, reply: Reply<Result<Value, String>>) {
    let Some((capture, file)) = RUNNING.take() else {
        return reply(Err("The recording has ended already".to_string()));
    };
    crate::tasks::start(async move {
        let stopped = async { capture.StopRecordAsync()?.await }.await;
        // The light beside the clock goes out.
        let _ = capture.cast::<IClosable>().and_then(|capture| capture.Close());
        if !keep {
            let _ = std::fs::remove_file(file);
            return reply(Ok(Value::Null));
        }
        let size = std::fs::metadata(&file).map(|about| about.len()).map_err(|error| error.to_string());
        reply(stopped.map_err(|error| words_of(&error)).and(size).map(
            |size| json!({ "url": address_of(&file), "name": "recording.m4a", "mime": "audio/mp4", "size": size }),
        ));
    });
}
