//! Folders of the computer.

use std::cell::Cell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::UNIX_EPOCH;

use windows_core::PCWSTR;

use super::{FolderFile, UserFolder};
use crate::bytes::Bytes;
use crate::files::path_of;
use crate::files::windows::{Wanted, choose};
use crate::module::{Cancel, Reply};
use crate::tasks::{background, main_thread};
use crate::windows::bindings::{
    CloseHandle, CreateEventW, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification, INFINITE, SHFILEOPSTRUCTW, SHFileOperationW, SetEvent,
    WAIT_OBJECT_0, WaitForMultipleObjects,
};
use crate::windows::net::address_of;
use crate::windows::{Here, wide};

fn answer<T: Send + 'static>(
    reply: Reply<Result<T, String>>,
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) {
    crate::tasks::start(async move {
        reply(background(move || work().map_err(|error| error.to_string())).await);
    });
}

/// The file with this name, which must not lead out of the folder.
fn file(folder: &UserFolder, name: &str) -> std::io::Result<PathBuf> {
    // A `:` names a disk, or something hidden inside of a file.
    if name.is_empty() || name.contains(['/', '\\', ':', '\0']) || matches!(name, "." | "..") {
        return Err(std::io::Error::other(format!("`{name}` is not a file name")));
    }
    Ok(path_of(folder.url()).join(name))
}

pub fn pick(reply: Reply<Option<UserFolder>>) {
    choose(Wanted::Folder, move |folder| reply(folder.map(|folder| UserFolder(address_of(&folder)))));
}

pub fn files(folder: UserFolder, ends: Vec<String>, reply: Reply<Result<Vec<FolderFile>, String>>) {
    answer(reply, move || {
        let mut files = Vec::new();
        for found in std::fs::read_dir(path_of(folder.url()))? {
            let found = found?;
            // A name that is no text cannot be asked for again. One can be gone since.
            let (Ok(name), Ok(about)) = (found.file_name().into_string(), found.metadata()) else { continue };
            let is_wanted = ends.is_empty() || ends.iter().any(|end| name.ends_with(end.as_str()));
            if about.is_file() && !is_hidden(&name, &about) && is_wanted {
                let changed = about.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
                let changed = changed.map_or(0.0, |since| since.as_secs_f64() * 1000.0);
                files.push(FolderFile { name, size: about.len(), changed });
            }
        }
        Ok(files)
    });
}

/// Programs from other systems begin the name with a dot.
fn is_hidden(name: &str, about: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 2;
    name.starts_with('.') || about.file_attributes() & HIDDEN != 0
}

pub fn read(folder: UserFolder, name: String, reply: Reply<Result<Bytes, String>>) {
    answer(reply, move || std::fs::read(file(&folder, &name)?).map(Bytes));
}

pub fn write(folder: UserFolder, name: String, contents: Bytes, reply: Reply<Result<(), String>>) {
    answer(reply, move || {
        let file = file(&folder, &name)?;
        // It gets the name at the end, so that the old one stays whole until then.
        let new = path_of(folder.url()).join(format!(".{name}.new"));
        let written = std::fs::write(&new, contents.0).and_then(|()| std::fs::rename(&new, file));
        if written.is_err() {
            let _ = std::fs::remove_file(new);
        }
        written
    });
}

pub fn rename(folder: UserFolder, name: String, new_name: String, reply: Reply<Result<(), String>>) {
    answer(reply, move || {
        let (from, to) = (file(&folder, &name)?, file(&folder, &new_name)?);
        // `a.md` can become `A.md`, which is the same file for Windows.
        if to.exists() && !name.to_lowercase().eq(&new_name.to_lowercase()) {
            return Err(std::io::Error::other(format!("there is a file `{new_name}` already")));
        }
        std::fs::rename(from, to)
    });
}

pub fn remove(folder: UserFolder, name: String, reply: Reply<Result<(), String>>) {
    answer(reply, move || {
        let file = file(&folder, &name)?;
        std::fs::metadata(&file)?;
        throw_away(&file)
    });
}

/// Moves a file to the recycle bin.
fn throw_away(file: &Path) -> std::io::Result<()> {
    // Windows wants its own strokes here, and a list that ends with a second zero.
    let mut list = wide(&file.to_string_lossy().replace('/', "\\"));
    list.push(0);
    let mut work = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE as u32,
        pFrom: list.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        ..Default::default()
    };
    // SAFETY: the list outlives the call, and zeros stand for nothing in the other places.
    let answer = unsafe { SHFileOperationW(&mut work) };
    if answer == 0 { Ok(()) } else { Err(std::io::Error::other(format!("Windows kept the file ({answer:#x})"))) }
}

/// Something of Windows to wait for, on another thread.
struct Handle(*mut c_void);

// SAFETY: a handle is a number that every thread of the program can use.
unsafe impl Send for Handle {}

impl Handle {
    /// The whole one: a closure would take only the pointer out of it, which cannot go elsewhere.
    fn get(&self) -> *mut c_void {
        self.0
    }
}

pub fn changes(folder: UserFolder, reply: Reply<()>) -> Cancel {
    let path = wide(&path_of(folder.url()).to_string_lossy());
    let kinds = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
    // SAFETY: the text ends with a zero, and an event needs neither rights nor a name.
    let (changed, stop) = unsafe {
        let changed = FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false.into(), kinds as u32);
        (changed, CreateEventW(null_mut(), true.into(), false.into(), PCWSTR::null()))
    };
    // -1 when the folder cannot be watched.
    if changed as isize == -1 {
        return Box::new(|| {});
    }
    let (home, reply) = (main_thread(), std::sync::Arc::new(Here::new((reply, Cell::new(true)))));
    let (own, seen, end) = (reply.clone(), Handle(changed), Handle(stop));
    std::thread::spawn(move || {
        // SAFETY: both are open until the end of this function, which closes them.
        unsafe {
            let all = [seen.get(), end.get()];
            while WaitForMultipleObjects(2, all.as_ptr(), false.into(), INFINITE) == WAIT_OBJECT_0.0 as u32 {
                // Several of them come for one file.
                std::thread::sleep(std::time::Duration::from_millis(150));
                let own = own.clone();
                home.run(move || {
                    if own.1.get() {
                        (own.0)(());
                    }
                });
                if !FindNextChangeNotification(seen.get()).as_bool() {
                    break;
                }
            }
            let _ = FindCloseChangeNotification(seen.get());
            // Whoever stops this may still be about to say so.
            WaitForMultipleObjects(1, &end.get(), false.into(), INFINITE);
            let _ = CloseHandle(end.get());
        }
    });
    let stop = Handle(stop);
    Box::new(move || {
        reply.1.set(false);
        // SAFETY: the thread closes it only after this.
        let _ = unsafe { SetEvent(stop.get()) };
    })
}
