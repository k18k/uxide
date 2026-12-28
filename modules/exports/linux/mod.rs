//! The dialog that asks where a file goes. Desktops have no sheet for sharing, so sharing asks for
//! a place too, as a page on the web does in a browser without one.

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{FileChooserAction, gio, glib};

use crate::bytes::Bytes;
use crate::module::Reply;

pub(super) fn save(name: String, _mime: String, data: Bytes, reply: Reply<Result<bool, String>>) {
    place(name, reply, move |file, done| {
        let flags = gio::FileCreateFlags::REPLACE_DESTINATION;
        file.replace_contents_async(data.0, None, false, flags, gio::Cancellable::NONE, move |written| {
            done(written.map(|_| ()).map_err(|(_, error)| error));
        });
    });
}

pub(super) fn save_file(url: String, name: String, _mime: String, reply: Reply<Result<bool, String>>) {
    place(name, reply, move |file, done| {
        let (from, flags) = (gio::File::for_uri(&url), gio::FileCopyFlags::OVERWRITE);
        from.copy_async(file, flags, glib::Priority::DEFAULT, gio::Cancellable::NONE, None, done);
    });
}

pub(super) fn share(name: String, mime: String, data: Bytes, reply: Reply<Result<(), String>>) {
    save(name, mime, data, std::rc::Rc::new(move |saved| reply(saved.map(|_| ()))));
}

pub(super) fn share_file(url: String, name: String, mime: String, reply: Reply<Result<(), String>>) {
    save_file(url, name, mime, std::rc::Rc::new(move |saved| reply(saved.map(|_| ()))));
}

type Done = Box<dyn FnOnce(Result<(), glib::Error>)>;

fn place(name: String, reply: Reply<Result<bool, String>>, write: impl FnOnce(&gio::File, Done) + 'static) {
    let set = move |dialog: &gtk4::FileChooserNative| dialog.set_current_name(&name);
    crate::files::linux::choose(FileChooserAction::Save, set, move |file| {
        let Some(file) = file else { return reply(Ok(false)) };
        let done = move |written: Result<(), glib::Error>| {
            reply(written.map(|()| true).map_err(|error| error.message().to_string()));
        };
        write(&file, Box::new(done));
    });
}
