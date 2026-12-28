//! The dialog for files, with pictures only.

use serde_json::Value;
use uxide::linux::gtk4;

use gtk4::prelude::*;

use crate::module::Reply;

pub(crate) fn pick_photo(reply: Reply<Option<Value>>) {
    let filter = gtk4::FileFilter::new();
    filter.add_mime_type("image/*");
    let set = |dialog: &gtk4::FileChooserNative| dialog.set_filter(&filter);
    crate::files::linux::choose(gtk4::FileChooserAction::Open, set, move |file| {
        crate::files::linux::describe(file, reply);
    });
}
