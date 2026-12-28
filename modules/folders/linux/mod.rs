//! Folders of the computer, or those that the portal hands to a Flatpak.

use std::rc::Rc;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use super::{FolderFile, UserFolder};
use crate::bytes::Bytes;
use crate::module::{Cancel, Reply};

const PRIORITY: glib::Priority = glib::Priority::DEFAULT;

fn told(error: glib::Error) -> String {
    error.message().to_string()
}

fn answer<T: 'static>(reply: Reply<Result<T, String>>, work: impl Future<Output = Result<T, String>> + 'static) {
    glib::spawn_future_local(async move { reply(work.await) });
}

/// The file with this name, which must not lead out of the folder.
fn file(folder: &UserFolder, name: &str) -> Result<gio::File, String> {
    if name.is_empty() || name.contains(['/', '\0']) || matches!(name, "." | "..") {
        return Err(format!("`{name}` is not a file name"));
    }
    Ok(gio::File::for_uri(folder.url()).child(name))
}

pub fn pick(reply: Reply<Option<UserFolder>>) {
    crate::files::linux::choose(
        gtk4::FileChooserAction::SelectFolder,
        |_| {},
        move |folder| {
            reply(folder.map(|folder| UserFolder(folder.uri().to_string())));
        },
    );
}

pub fn files(folder: UserFolder, ends: Vec<String>, reply: Reply<Result<Vec<FolderFile>, String>>) {
    answer(reply, async move {
        const WANTED: &str = "standard::name,standard::type,standard::size,standard::is-hidden,time::modified";
        const AT_ONCE: i32 = 100;
        let flags = gio::FileQueryInfoFlags::NONE;
        let all = gio::File::for_uri(folder.url());
        let all = all.enumerate_children_future(WANTED, flags, PRIORITY).await.map_err(told)?;
        let mut files = Vec::new();
        loop {
            let some = all.next_files_future(AT_ONCE, PRIORITY).await.map_err(told)?;
            if some.is_empty() {
                break;
            }
            for found in some {
                // A name that is no text cannot be asked for again.
                let Some(name) = found.name().to_str().map(str::to_string) else { continue };
                let is_wanted = ends.is_empty() || ends.iter().any(|end| name.ends_with(end.as_str()));
                if found.file_type() == gio::FileType::Regular && !found.is_hidden() && is_wanted {
                    let changed = found
                        .modification_date_time()
                        .map_or(0.0, |at| at.to_unix() as f64 * 1000.0 + f64::from(at.microsecond()) / 1000.0);
                    files.push(FolderFile { name, size: found.size() as u64, changed });
                }
            }
        }
        Ok(files)
    });
}

pub fn read(folder: UserFolder, name: String, reply: Reply<Result<Bytes, String>>) {
    answer(reply, async move {
        let (contents, _) = file(&folder, &name)?.load_contents_future().await.map_err(told)?;
        Ok(Bytes(contents.to_vec()))
    });
}

pub fn write(folder: UserFolder, name: String, contents: Bytes, reply: Reply<Result<(), String>>) {
    answer(reply, async move {
        // GLib writes into another file and gives it the name at the end.
        let written =
            file(&folder, &name)?.replace_contents_future(contents.0, None, false, gio::FileCreateFlags::NONE);
        written.await.map(|_| ()).map_err(|(_, error)| told(error))
    });
}

pub fn rename(folder: UserFolder, name: String, new_name: String, reply: Reply<Result<(), String>>) {
    answer(reply, async move {
        file(&folder, &new_name)?;
        file(&folder, &name)?.set_display_name_future(&new_name, PRIORITY).await.map(|_| ()).map_err(told)
    });
}

pub fn remove(folder: UserFolder, name: String, reply: Reply<Result<(), String>>) {
    answer(reply, async move { file(&folder, &name)?.trash_future(PRIORITY).await.map_err(told) });
}

pub fn changes(folder: UserFolder, reply: Reply<()>) -> Cancel {
    let folder = gio::File::for_uri(folder.url());
    let Ok(watch) = folder.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else {
        return Box::new(|| {});
    };
    let waits = Rc::new(std::cell::Cell::new(false));
    watch.connect_changed(move |_, _, _, _| {
        // Several of them come for one file.
        const PAUSE: std::time::Duration = std::time::Duration::from_millis(150);
        if !waits.replace(true) {
            let (reply, waits) = (reply.clone(), waits.clone());
            glib::timeout_add_local_once(PAUSE, move || {
                waits.set(false);
                reply(());
            });
        }
    });
    Box::new(move || {
        watch.cancel();
    })
}
