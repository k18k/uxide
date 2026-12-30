//! Asks Windows to leave the screen on.

use crate::module::Reply;
use crate::windows::bindings::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};

pub(super) fn keep(on: bool, reply: Reply<()>) {
    let wanted = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: it takes a number. It holds for the thread that calls it, which lives as long as the app.
    unsafe { SetThreadExecutionState(wanted) };
    reply(());
}

/// The screen of a computer does not turn.
pub(super) fn lock(_orientation: String, reply: Reply<()>) {
    reply(());
}
