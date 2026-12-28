//! A window with the picture of the camera.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use serde_json::Value;

use crate::linux::gstreamer::{FRAMES, Picture, Pipeline};
use crate::module::Reply;
use crate::platform::guard;

/// The camera of the desktop, or another one: `UXIDE_CAMERA="v4l2src device=/dev/video2"`.
fn camera() -> Result<Pipeline, String> {
    let source = std::env::var("UXIDE_CAMERA").unwrap_or_else(|_| "autovideosrc".to_string());
    Pipeline::new(&format!("{source} ! {FRAMES}"))
}

type Closed = Rc<dyn Fn(Option<Result<Picture, String>>)>;

/// Opens the window. `look` sees every picture and ends with `true`. `done` runs once: with the
/// last picture, with nothing if the user has closed the window, or with what is wrong.
pub(crate) fn open(
    hint: &str,
    button: bool,
    look: impl Fn(&Picture) -> bool + 'static,
    done: impl FnOnce(Option<Result<Picture, String>>) + 'static,
) {
    let pipeline = match camera() {
        Ok(pipeline) => Rc::new(pipeline),
        Err(reason) => return done(Some(Err(reason))),
    };
    let Some(frames) = pipeline.named("frames") else { return done(None) };
    let shown = gtk4::Picture::builder().hexpand(true).vexpand(true).build();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    content.append(&shown);
    if !hint.is_empty() {
        content.append(&gtk4::Label::builder().label(hint).wrap(true).margin_bottom(12).build());
    }
    let shutter = gtk4::Button::builder()
        .icon_name("camera-photo-symbolic")
        .halign(gtk4::Align::Center)
        .margin_bottom(12)
        .css_classes(["circular", "suggested-action"])
        .sensitive(false)
        .build();
    if button {
        content.append(&shutter);
    }
    let window = gtk4::Window::builder().modal(true).default_width(720).default_height(560).child(&content).build();
    window.set_transient_for(crate::linux::app_window().as_ref());

    // The window goes with the first answer, and the camera with the window.
    let answered = Cell::new(Some(done));
    let weak = window.downgrade();
    let end: Closed = Rc::new(move |answer| {
        let Some(done) = answered.take() else { return };
        if let Some(window) = weak.upgrade() {
            window.destroy();
        }
        done(answer);
    });
    let last = Rc::new(RefCell::new(None::<Picture>));
    shutter.connect_clicked({
        let (end, last) = (end.clone(), last.clone());
        move |_| guard(|| end(last.take().map(Ok)))
    });
    window.connect_close_request({
        let end = end.clone();
        move |_| {
            guard(|| end(None));
            glib::Propagation::Proceed
        }
    });
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed({
        let end = end.clone();
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                guard(|| end(None));
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);

    pipeline.play();
    let watched = window.downgrade();
    glib::timeout_add_local(Duration::from_millis(33), move || {
        // The camera stops when this ends, because nothing else has it.
        if watched.upgrade().is_none_or(|window| !window.is_visible()) {
            return glib::ControlFlow::Break;
        }
        if let Some(reason) = pipeline.error() {
            guard(|| end(Some(Err(reason))));
            return glib::ControlFlow::Break;
        }
        if let Some(picture) = pipeline.frame(&frames) {
            shown.set_paintable(Some(&picture.texture()));
            if !shutter.is_sensitive() {
                shutter.set_sensitive(true);
                shutter.grab_focus();
            }
            let mut is_found = false;
            guard(|| is_found = look(&picture));
            if is_found {
                guard(|| end(Some(Ok(picture))));
                return glib::ControlFlow::Break;
            }
            last.replace(Some(picture));
        }
        glib::ControlFlow::Continue
    });
    window.present();
}

pub(super) fn take_photo(reply: Reply<Option<Value>>) {
    open(
        "",
        true,
        |_| false,
        move |answer| match answer {
            None => reply(None),
            Some(Ok(picture)) => match keep(&picture) {
                Ok(file) => crate::files::linux::describe(Some(file), reply),
                Err(reason) => {
                    crate::platform::platform().show_error(&format!("The photo could not be kept: {reason}"));
                    reply(None);
                }
            },
            // As on the other platforms: without a camera the user chooses a photo.
            Some(Err(_)) => crate::photos::linux::pick_photo(reply),
        },
    );
}

/// Writes a photo where the system clears it away some day.
fn keep(picture: &Picture) -> Result<gio::File, String> {
    let folder = glib::user_cache_dir().join(crate::app_info().id).join("photos");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = folder.join(format!("photo-{}.jpg", glib::real_time()));
    let (width, height) = (picture.width, picture.height);
    let line = picture.bytes.len() / height as usize;
    // JPEG has no alpha, and newer systems refuse to write a picture that has.
    let points = picture.bytes.chunks_exact(line).flat_map(|line| line[..width as usize * 4].as_chunks::<4>().0);
    let bytes = glib::Bytes::from_owned(points.flat_map(|point| [point[0], point[1], point[2]]).collect::<Vec<u8>>());
    let colors = gtk4::gdk_pixbuf::Colorspace::Rgb;
    let photo = gtk4::gdk_pixbuf::Pixbuf::from_bytes(&bytes, colors, false, 8, width, height, width * 3);
    photo.savev(&path, "jpeg", &[("quality", "92")]).map_err(|error| error.message().to_string())?;
    Ok(gio::File::for_path(path))
}
