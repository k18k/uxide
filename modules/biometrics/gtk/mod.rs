//! Linux has no way for an app to ask for a finger or a face, so none is there.

use crate::module::Reply;

pub(super) fn available(reply: Reply<bool>) {
    reply(false);
}

pub(super) fn unlock(_reason: String, _other_way: String, reply: Reply<bool>) {
    reply(false);
}

pub(super) fn has_code(reply: Reply<bool>) {
    reply(false);
}

pub(super) fn unlock_with_code(_reason: String, reply: Reply<bool>) {
    reply(false);
}
