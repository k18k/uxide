//! Asks the desktop not to become idle.

use std::cell::Cell;

use uxide::linux::gtk4;

use gtk4::prelude::*;

use crate::module::Reply;

pub(super) fn keep(on: bool, reply: Reply<()>) {
    thread_local! {
        static ASKED: Cell<Option<u32>> = const { Cell::new(None) };
    }
    let window = crate::linux::app_window();
    if let Some(app) = window.as_ref().and_then(|window| window.application()) {
        if let Some(asked) = ASKED.take() {
            app.uninhibit(asked);
        }
        if on {
            // Zero is for a desktop that does not listen.
            let asked = app.inhibit(window.as_ref(), gtk4::ApplicationInhibitFlags::IDLE, Some("in use"));
            ASKED.set(Some(asked).filter(|asked| *asked != 0));
        }
    }
    reply(());
}

/// The screen of a computer does not turn.
pub(super) fn lock(_orientation: String, reply: Reply<()>) {
    reply(());
}
