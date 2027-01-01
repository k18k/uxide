//! `uxide test` does not run apps for Windows yet, and the command says so before it builds one. An
//! app that is asked all the same says it too.

use serde_json::Value;

use crate::module::Reply;

fn refuse() {
    crate::platform::platform().show_error(
        "`uxide test` does not run apps for Windows yet: `cargo test` runs the same tests without a window",
    );
}

pub(super) fn clear(_reply: Reply<()>) {
    refuse();
}

pub(super) fn ready(_reply: Reply<()>) {
    refuse();
}

pub(super) fn look(_reply: Reply<Vec<Value>>) {
    refuse();
}

pub(super) fn show(_index: usize, _reply: Reply<()>) {
    refuse();
}

pub(super) fn type_text(_text: String, _reply: Reply<()>) {
    refuse();
}

pub(super) fn touch(_what: String, _x: f64, _y: f64, _reply: Reply<()>) {
    refuse();
}

pub(super) fn pick(_x: f64, _y: f64, _option: String, _reply: Reply<bool>) {
    refuse();
}

pub(super) fn press_key(_key: String, _ctrl: bool, _shift: bool, _alt: bool, _reply: Reply<()>) {
    refuse();
}

pub(super) fn press_call(_what: String, _reply: Reply<bool>) {
    refuse();
}

/// Only a browser tells about a panic this way.
#[allow(dead_code)]
pub(super) fn failed(_message: String, _reply: Reply<()>) {
    refuse();
}

pub(super) fn picture(_reply: Reply<String>) {
    refuse();
}
