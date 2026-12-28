//! Recording does not work on Linux yet, and says so.

use serde_json::Value;

use crate::module::Reply;

pub(super) fn start(reply: Reply<Result<(), String>>) {
    reply(Err("Recording is not there yet in apps for Linux".to_string()));
}

pub(super) fn stop(_keep: bool, reply: Reply<Result<Value, String>>) {
    reply(Err("Recording is not there yet in apps for Linux".to_string()));
}
