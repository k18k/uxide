//! The dialog that asks where a file goes, and the share sheet of Windows.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::bytes::Bytes;
use crate::files::path_of;
use crate::files::windows::{Wanted, choose};
use crate::module::Reply;
use crate::platform::{Folder, platform};
use crate::tasks::background;

pub(super) fn save(name: String, _mime: String, data: Bytes, reply: Reply<Result<bool, String>>) {
    place(name, reply, move |path| std::fs::write(path, data.0));
}

pub(super) fn save_file(url: String, name: String, _mime: String, reply: Reply<Result<bool, String>>) {
    place(name, reply, move |path| std::fs::copy(path_of(&url), path).map(|_| ()));
}

fn place(
    name: String,
    reply: Reply<Result<bool, String>>,
    write: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
) {
    choose(Wanted::Place(name), move |path| {
        let Some(path) = path else { return reply(Ok(false)) };
        crate::tasks::start(async move {
            let written = background(move || write(&path).map(|()| true).map_err(|error| error.to_string()));
            reply(written.await);
        });
    });
}

pub(super) fn share(name: String, _mime: String, data: Bytes, reply: Reply<Result<(), String>>) {
    hand_out(name, reply, move |path| std::fs::write(path, data.0));
}

pub(super) fn share_file(url: String, name: String, _mime: String, reply: Reply<Result<(), String>>) {
    hand_out(name, reply, move |path| std::fs::copy(path_of(&url), path).map(|_| ()));
}

/// Another program gets a file and not its contents, so there has to be one with this name.
fn hand_out(
    name: String,
    reply: Reply<Result<(), String>>,
    write: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
) {
    let folder = platform().folder(Folder::Cache).unwrap_or_else(std::env::temp_dir).join("shared");
    crate::tasks::start(async move {
        let written = background(move || -> Result<PathBuf, String> {
            std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            let path = folder.join(name);
            write(&path).map(|()| path).map_err(|error| error.to_string())
        });
        match written.await {
            Ok(path) => crate::windows::share::share_file(path, Rc::new(move |shared| reply(shared))),
            Err(error) => reply(Err(error)),
        }
    });
}
