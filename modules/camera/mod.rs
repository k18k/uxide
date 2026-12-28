//! Taking a photo.

use serde_json::Value;
use uxide_macros::native_module;

use crate::files::{PickedFile, receive};

#[cfg(all(uxide_desktop, target_os = "linux"))]
pub(crate) mod linux;

// Tests know this, the photos and the files as "Files".
#[native_module(ios = "UxideCamera", android = "dev.uxide.Camera", web = "UxideCamera", linux = linux)]
trait Files {
    fn take_photo() -> Option<Value>;
}

/// Lets the user take a photo with the camera; `done` runs if they do. iOS
/// needs `NSCameraUsageDescription` in `uxide.toml`. Without a camera, the
/// user chooses a photo instead.
pub fn take_photo(done: impl FnOnce(PickedFile) + 'static) {
    Files::take_photo().then(receive(done));
}
