//! The dialog for files, with pictures only.

use serde_json::Value;

use crate::files::windows::{Wanted, choose, describe};
use crate::module::Reply;

pub(crate) fn pick_photo(reply: Reply<Option<Value>>) {
    choose(Wanted::Photo, move |path| describe(path, reply));
}
