//! The dialog for files, with pictures only.

use uxide::gtk::gtk4;
use uxv::Json;

use gtk4::prelude::*;

use crate::module::Reply;

pub(crate) fn pick_photo(reply: Reply<Option<Json<'static>>>) {
    let filter = gtk4::FileFilter::new();
    filter.add_mime_type("image/*");
    let set = |dialog: &gtk4::FileChooserNative| dialog.set_filter(&filter);
    crate::files::gtk::choose(gtk4::FileChooserAction::Open, set, move |file| {
        crate::files::gtk::describe(file, reply);
    });
}
