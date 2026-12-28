//! Choosing a photo.

use serde_json::Value;
use uxide_macros::native_module;

use crate::files::{PickedFile, receive};

// Tests know this, the camera and the files as "Files".
#[cfg(all(uxide_desktop, target_os = "linux"))]
pub(crate) mod linux;

#[native_module(ios = "UxidePhotos", android = "dev.uxide.Photos", web = "UxidePhotos", linux = linux)]
trait Files {
    fn pick_photo() -> Option<Value>;
}

/// Lets the user choose a photo; `done` runs if they do. No permission is
/// needed. On phones the photo arrives as an upright JPEG, at most 2560
/// pixels long and without the place where it was taken.
pub fn pick_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::pick_photo().then(receive(done));
}
