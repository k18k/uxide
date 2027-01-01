//! The dialog for files. In a Flatpak it is the portal, which gives the app this one file.

use uxide::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::{FileChooserAction, gio, glib};
use uxv::{Json, json};

use crate::module::Reply;

/// Opens the dialog; `done` gets the file, or nothing if the user has closed it.
pub(crate) fn choose(
    action: FileChooserAction,
    set: impl FnOnce(&gtk4::FileChooserNative),
    done: impl FnOnce(Option<gio::File>) + 'static,
) {
    let window = crate::gtk::app_window();
    let dialog = gtk4::FileChooserNative::new(None, window.as_ref(), action, None, None);
    dialog.set_modal(true);
    set(&dialog);
    // Nobody else keeps the dialog, so its own handler does, until it is answered.
    let kept = std::cell::RefCell::new(Some((dialog.clone(), done)));
    dialog.connect_response(move |dialog, answer| {
        let Some((_own, done)) = kept.take() else { return };
        done(dialog.file().filter(|_| answer == gtk4::ResponseType::Accept));
        dialog.destroy();
    });
    dialog.show();
}

/// Tells about a file what an app wants to know. The answer has the shape that the other
/// platforms send.
pub(crate) fn describe(file: Option<gio::File>, reply: Reply<Option<Json<'static>>>) {
    let Some(file) = file else { return reply(None) };
    let url = file.uri().to_string();
    let wanted = "standard::display-name,standard::content-type,standard::size";
    let done = move |found: Result<gio::FileInfo, glib::Error>| match found {
        Ok(found) => {
            let mime = found.content_type().and_then(|kind| gio::content_type_get_mime_type(&kind));
            let mime = mime.map(String::from).unwrap_or_default();
            reply(Some(
                json!({ "url": url, "name": found.display_name().as_str(), "mime": mime, "size": found.size() }),
            ));
        }
        Err(error) => {
            crate::platform::platform().show_error(&format!("The file could not be opened: {}", error.message()));
            reply(None);
        }
    };
    let priority = glib::Priority::DEFAULT;
    file.query_info_async(wanted, gio::FileQueryInfoFlags::NONE, priority, gio::Cancellable::NONE, done);
}

pub(super) fn pick_file(reply: Reply<Option<Json<'static>>>) {
    choose(FileChooserAction::Open, |_| {}, move |file| describe(file, reply));
}
