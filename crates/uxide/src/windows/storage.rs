//! The folders of the app, and the small values it keeps.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::platform::Folder;

thread_local! {
    static VALUES: RefCell<Option<BTreeMap<String, String>>> = const { RefCell::new(None) };
}

/// The name of the app's folders. The id is the same in every version of the app.
fn name() -> String {
    let id = crate::app_info().id;
    if !id.is_empty() {
        return id;
    }
    // Without `uxide.toml`: the name of the program.
    let program = std::env::current_exe().ok();
    program.and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned())).unwrap_or("uxide".into())
}

pub(super) fn folder(kind: Folder) -> PathBuf {
    // Not the folder that goes with the user to other computers.
    let own = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join(name());
    match kind {
        Folder::Data => own.join("Data"),
        Folder::Cache => own.join("Cache"),
    }
}

fn file() -> PathBuf {
    folder(Folder::Data).join("storage.json")
}

fn with<T>(read: impl FnOnce(&mut BTreeMap<String, String>) -> T) -> T {
    VALUES.with_borrow_mut(|values| {
        read(values.get_or_insert_with(|| {
            let Ok(text) = std::fs::read(file()) else { return BTreeMap::new() };
            serde_json::from_slice(&text).unwrap_or_else(|error| {
                // Kept beside the new one, for whoever can still read something in it.
                eprintln!("uxide: {} cannot be read and is put aside: {error}", file().display());
                let _ = std::fs::rename(file(), file().with_extension("broken.json"));
                BTreeMap::new()
            })
        }))
    })
}

pub(super) fn get(key: &str) -> Option<String> {
    with(|values| values.get(key).cloned())
}

pub(super) fn set(key: &str, value: Option<&str>) {
    let written = with(|values| {
        match value {
            Some(value) if values.get(key).is_some_and(|known| known == value) => return Ok(()),
            Some(value) => values.insert(key.to_string(), value.to_string()),
            None => values.remove(key),
        };
        let text = serde_json::to_vec(values).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(folder(Folder::Data)).map_err(|error| error.to_string())?;
        // Into another file first, so that a crash or a full disk leaves the old one whole.
        let new = file().with_extension("new.json");
        std::fs::write(&new, &text).and_then(|()| std::fs::rename(&new, file())).map_err(|error| error.to_string())
    });
    if let Err(error) = written {
        panic!("a value could not be stored in {}: {error}", file().display());
    }
}
