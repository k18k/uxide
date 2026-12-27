//! What an app can do when a newer version of its patchable components has come. It is the
//! same in the app, in its packages, and on the web, where nothing ever comes.

use std::cell::Cell;

use super::inside::{News, tell};
use crate::Signal;
use crate::reactive::permanent_signal;

thread_local! {
    static READY: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

fn ready() -> Signal<bool> {
    READY.get().unwrap_or_else(|| {
        let signal = permanent_signal(false);
        READY.set(Some(signal));
        signal
    })
}

pub(crate) fn hear(is_ready: bool) {
    ready().set(is_ready);
}

/// For a package that starts later.
pub(crate) fn is_ready() -> bool {
    ready().get_untracked()
}

/// Whether a newer version of the app's patchable components is on this device. It runs
/// after the next start, or at once with [`apply_patch`]. Reactive.
///
/// ```
/// use uxide::patches::{apply_patch, patch_ready};
/// use uxide::prelude::*;
///
/// #[component]
/// fn NewVersion() -> impl IntoView {
///     ux! {
///         if patch_ready() {
///             Button { on_click: apply_patch, "Load the new version" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { NewVersion {} });
/// # assert!(app.texts().is_empty());
/// ```
pub fn patch_ready() -> bool {
    ready().get()
}

/// Shows the version of [`patch_ready`] now. The patchable components on the screen are
/// built anew: they keep what they were given, and lose their own state and the screens that
/// they have opened.
pub fn apply_patch() {
    if is_ready() {
        hear(false);
        tell(|| News::PatchReady(false));
        apply();
    }
}

#[cfg(target_os = "wasi")]
pub(crate) fn apply() {
    tell(|| News::ApplyPatch);
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn apply() {
    super::base::renew_all();
}

#[cfg(all(target_family = "wasm", not(target_os = "wasi")))]
fn apply() {}
