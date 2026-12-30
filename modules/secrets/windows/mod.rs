//! Secrets in files that only this user can read: Windows encrypts them with a key that comes from
//! the user's account. The list of passwords in the system would take no long ones.

use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_core::PCWSTR;

use crate::module::Reply;
use crate::platform::{Folder, platform};
use crate::windows::bindings::{CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData, DATA_BLOB, LocalFree};

pub(super) fn get(key: String, reply: Reply<Option<String>>) {
    let found = match std::fs::read(file(&key)) {
        Ok(locked) => {
            turn(&locked, false).and_then(|value| String::from_utf8(value).map_err(|error| error.to_string()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return reply(None),
        Err(error) => Err(error.to_string()),
    };
    reply(found.map_err(|error| tell("read", &error)).ok());
}

pub(super) fn set(key: String, value: String, reply: Reply<()>) {
    let file = file(&key);
    let written = turn(value.as_bytes(), true).and_then(|locked| {
        // Into another file first, so that a crash or a full disk leaves the old one whole.
        let new = file.with_extension("new");
        std::fs::create_dir_all(file.parent().unwrap_or(&file))
            .and_then(|()| std::fs::write(&new, locked))
            .and_then(|()| std::fs::rename(&new, &file))
            .map_err(|error| error.to_string())
    });
    if let Err(error) = written {
        tell("kept", &error);
    }
    reply(());
}

pub(super) fn remove(key: String, reply: Reply<()>) {
    match std::fs::remove_file(file(&key)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => tell("removed", &error.to_string()),
        _ => {}
    }
    reply(());
}

fn tell(what: &str, error: &str) {
    platform().show_error(&format!("A secret could not be {what}: {error}"));
}

/// Any key makes a name: Windows takes no `:` and no `/`, and `A` is the same as `a` there.
fn file(key: &str) -> PathBuf {
    let name: String = key.bytes().map(|byte| format!("{byte:02x}")).collect();
    let folder = platform().folder(Folder::Data).unwrap_or_default().join("Secrets");
    // A name can have 255 letters.
    let parts = name.as_bytes().chunks(200).map(|part| String::from_utf8_lossy(part).into_owned());
    folder.join(parts.collect::<PathBuf>()).with_extension("secret")
}

/// Encrypts something, or makes it readable again.
fn turn(bytes: &[u8], locks: bool) -> Result<Vec<u8>, String> {
    let given = DATA_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() };
    let mut made = DATA_BLOB::default();
    let quiet = CRYPTPROTECT_UI_FORBIDDEN as u32;
    // SAFETY: Windows only reads `given`, which is as long as it says, and puts something of its own
    // into `made`. That is copied and then given back.
    unsafe {
        let done = if locks {
            CryptProtectData(&given, PCWSTR::null(), null(), null_mut(), null_mut(), quiet, &mut made)
        } else {
            CryptUnprotectData(&given, null_mut(), null(), null_mut(), null_mut(), quiet, &mut made)
        };
        done.ok().map_err(|error| error.message())?;
        let copy = match made.cbData {
            0 => Vec::new(),
            size => std::slice::from_raw_parts(made.pbData, size as usize).to_vec(),
        };
        LocalFree(made.pbData.cast());
        Ok(copy)
    }
}
