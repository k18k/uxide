//! A dialog with the picture of the camera.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use uxv::Json;
use windows_core::Interface;

use crate::module::Reply;
use crate::platform::{guard, platform};
use crate::windows::bindings::{
    AutomationProperties, Button, ButtonBase, ContentControl, FontFamily, FrameworkElement, HorizontalAlignment,
    IClosable, IMediaCapture5, IMediaCaptureInitializationSettings5, IMediaPlaybackSource, IMediaPlayer, IMediaPlayer3,
    IMediaPlayerElement, IMediaPlayerSource2, IStorageFile, ImageEncodingProperties, MediaCapture,
    MediaCaptureInitializationSettings, MediaCaptureMemoryPreference, MediaCaptureSharingMode, MediaFrameSource,
    MediaFrameSourceKind, MediaPlayer, MediaPlayerElement, MediaSource, MediaStreamType, Panel, StackPanel,
    StorageFile, StreamingCaptureMode, TextBlock, TextWrapping, UIElement,
};
use crate::windows::net::words_of;
use crate::windows::{Here, base, dialogs, did, random_name};

/// A camera that is on. Its light goes out with [`close`](Self::close).
pub(crate) struct Camera {
    capture: MediaCapture,
    player: MediaPlayer,
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.close();
    }
}

impl Camera {
    /// The usual camera, or the one with this name together with whoever uses it.
    pub(crate) async fn open(shared: Option<String>) -> Result<Camera, String> {
        Self::begin(shared).await.map_err(|error| words_of(&error))
    }

    async fn begin(shared: Option<String>) -> windows_core::Result<Camera> {
        let settings = MediaCaptureInitializationSettings::new()?;
        settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        let more: IMediaCaptureInitializationSettings5 = settings.cast()?;
        more.SetMemoryPreference(MediaCaptureMemoryPreference::Auto)?;
        if let Some(name) = shared {
            settings.SetVideoDeviceId(&name)?;
            more.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
        }
        // From here on it is closed also when something fails.
        let camera = Camera { capture: MediaCapture::new()?, player: MediaPlayer::new()? };
        camera.capture.InitializeWithSettingsAsync(&settings)?.await?;
        let mut best: Option<MediaFrameSource> = None;
        for pair in camera.capture.cast::<IMediaCapture5>()?.FrameSources()? {
            let (source, about) = (pair.Value()?, pair.Value()?.Info()?);
            // Others see warmth, or how far away things are.
            if about.SourceKind()? != MediaFrameSourceKind::Color {
                continue;
            }
            let is_preview = about.MediaStreamType()? == MediaStreamType::VideoPreview;
            if is_preview || best.is_none() {
                best = Some(source);
            }
        }
        // `E_NOTFOUND`, as if there was no camera at all.
        let best =
            best.ok_or_else(|| windows_core::Error::from_hresult(windows_core::HRESULT(0x8007_0490_u32 as i32)))?;
        camera.player.cast::<IMediaPlayer3>()?.CommandManager()?.SetIsEnabled(false)?;
        camera
            .player
            .cast::<IMediaPlayerSource2>()?
            .SetSource(&MediaSource::CreateFromMediaFrameSource(&best)?.cast::<IMediaPlaybackSource>()?)?;
        camera.player.cast::<IMediaPlayer>()?.Play()?;
        Ok(camera)
    }

    pub(crate) fn close(&self) {
        let _ = self.player.cast::<IClosable>().and_then(|player| player.Close());
        let _ = self.capture.cast::<IClosable>().and_then(|capture| capture.Close());
    }

    /// The picture, with something below it.
    pub(crate) fn view(&self, below: Option<UIElement>) -> UIElement {
        let picture = did(MediaPlayerElement::new());
        did(base::<IMediaPlayerElement>(&picture).SetMediaPlayer(&self.player));
        let sized: FrameworkElement = base(&picture);
        // As wide as a dialog can be. The height is the one of most cameras.
        did(sized.SetWidth(480.0));
        did(sized.SetHeight(360.0));
        let content = did(StackPanel::new());
        did(content.SetSpacing(12.0));
        let all = did(base::<Panel>(&content).Children());
        did(all.Append(&base::<UIElement>(&picture)));
        below.iter().for_each(|below| did(all.Append(below)));
        base(&content)
    }

    /// Writes a photo where the system clears it away some day.
    async fn photo(&self) -> Result<PathBuf, String> {
        let folder = platform().folder(crate::Folder::Cache).unwrap_or_else(std::env::temp_dir).join("photos");
        let path = folder.join(format!("photo-{}.jpg", random_name()));
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::File::create(&path))
            .map_err(|error| error.to_string())?;
        let written = async {
            // Windows wants its own strokes here.
            let place = path.to_string_lossy().replace('/', "\\");
            let file: IStorageFile = StorageFile::GetFileFromPathAsync(&place)?.await?.cast()?;
            self.capture.CapturePhotoToStorageFileAsync(&ImageEncodingProperties::CreateJpeg()?, &file)?.await
        };
        match written.await {
            Ok(()) => Ok(path),
            Err(error) => {
                let _ = std::fs::remove_file(path);
                Err(words_of(&error))
            }
        }
    }
}

/// A line of text for below the picture.
pub(crate) fn line(text: &str) -> UIElement {
    let line = did(TextBlock::new());
    did(line.SetText(text));
    did(line.SetTextWrapping(TextWrapping::Wrap));
    base(&line)
}

fn shutter() -> Button {
    let icon = did(TextBlock::new());
    did(icon.SetFontFamily(&did(FontFamily::CreateInstanceWithName("Segoe Fluent Icons"))));
    did(icon.SetFontSize(20.0));
    did(icon.SetText("\u{E722}"));
    let button = did(Button::new());
    did(base::<ContentControl>(&button).SetContent(&icon));
    did(AutomationProperties::SetName(&base::<UIElement>(&button), "Photo"));
    did(base::<FrameworkElement>(&button).SetHorizontalAlignment(HorizontalAlignment::Center));
    button
}

type Answer = Rc<Cell<Option<Reply<Option<Json<'static>>>>>>;

pub(super) fn take_photo(reply: Reply<Option<Json<'static>>>) {
    crate::tasks::start(async move {
        // As on the other platforms: without a camera the user chooses a photo.
        let Ok(camera) = Camera::open(None).await else { return crate::photos::windows::pick_photo(reply) };
        let camera = Rc::new(camera);
        // Whoever comes first takes it: the photo, or the button to leave.
        let answer: Answer = Rc::new(Cell::new(Some(reply)));
        let (button, dialog, is_busy) = (shutter(), Rc::new(Cell::new(0)), Cell::new(false));
        let content = camera.view(Some(base(&button)));
        let own = Here::new((camera.clone(), answer.clone(), dialog.clone(), is_busy));
        did(base::<ButtonBase>(&button).Click(move |_, _| {
            guard(|| {
                let (camera, answer, dialog, is_busy) = &*own;
                if !is_busy.replace(true) {
                    crate::tasks::start(shoot(camera.clone(), answer.clone(), dialog.get()));
                }
            });
        }))
        .into_token();
        dialog.set(dialogs::wait(Some(content), move || {
            camera.close();
            if let Some(reply) = answer.take() {
                reply(None);
            }
        }));
    });
}

async fn shoot(camera: Rc<Camera>, answer: Answer, dialog: u64) {
    let photo = camera.photo().await;
    camera.close();
    let Some(reply) = answer.take() else {
        // The user has closed it meanwhile.
        let _ = photo.map(std::fs::remove_file);
        return;
    };
    dialogs::take_back(dialog);
    match photo {
        Ok(path) => crate::files::windows::describe(Some(path), reply),
        Err(reason) => {
            platform().show_error(&format!("The photo could not be kept: {reason}"));
            reply(None);
        }
    }
}
