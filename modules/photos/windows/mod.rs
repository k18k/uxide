//! The dialog for files, with pictures only.

use uxv::Json;

use crate::files::windows::{Wanted, choose, describe};
use crate::module::Reply;

pub(crate) fn pick_photo(reply: Reply<Option<Json<'static>>>) {
    choose(Wanted::Photo, move |path| describe(path, reply));
}
