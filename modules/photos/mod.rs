//! Choosing a photo.

use serde_json::Value;
use uxide_macros::native_module;

use crate::files::{PickedFile, receive};

// Tests know this, the camera and the files as "Files".
#[cfg(uxide_gtk)]
pub(crate) mod gtk;
#[cfg(uxide_windows)]
pub(crate) mod windows;

#[native_module(ios = "UxidePhotos", android = "dev.uxide.Photos", web = "UxidePhotos", gtk = gtk, windows = windows, mac)]
trait Files {
    fn pick_photo() -> Option<Value>;
}

/// Lets the user choose a photo; `done` runs if they do. No permission is
/// needed. On phones the photo arrives as an upright JPEG, at most 2560
/// pixels long and without the place where it was taken.
pub fn pick_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_photo().then(receive(done));
}
