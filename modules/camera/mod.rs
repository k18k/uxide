//! Taking a photo.

use uxide_macros::native_module;
use uxv::Json;

use crate::files::{PickedFile, receive};

#[cfg(uxide_gtk)]
pub(crate) mod gtk;
#[cfg(uxide_windows)]
pub(crate) mod windows;

// Tests know this, the photos and the files as "Files".
#[native_module(ios = "UxideCamera", android = "dev.uxide.Camera", web = "UxideCamera", gtk = gtk, windows = windows, mac)]
trait Files {
    fn take_photo() -> Option<Json<'static>>;
}

/// Lets the user take a photo with the camera; `done` runs if they do. iOS
/// needs `NSCameraUsageDescription` in `uxide.toml`. Without a camera, the
/// user chooses a photo instead.
pub fn take_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::take_photo().then(receive(done));
}
