//! An app in a window has no picture before its window, so there is nothing to keep.

use crate::module::Reply;

pub(super) fn keep(reply: Reply<()>) {
    reply(());
}

pub(super) fn hide(reply: Reply<()>) {
    reply(());
}
