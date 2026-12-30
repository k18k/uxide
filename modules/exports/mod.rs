//! Handing files out: to another app, or to a place that the user chooses.

use uxide_macros::native_module;

use crate::bytes::Bytes;
use crate::files::{PickedFile, file_name};
use crate::platform::platform;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideExports", android = "dev.uxide.Exports", web = "UxideExports", gtk = gtk, windows = windows, mac)]
trait Exports {
    fn share(name: String, mime: String, data: Bytes) -> Result<(), String>;
    fn save(name: String, mime: String, data: Bytes) -> Result<bool, String>;
    fn share_file(url: String, name: String, mime: String) -> Result<(), String>;
    fn save_file(url: String, name: String, mime: String) -> Result<bool, String>;
}

impl PickedFile {
    /// Opens the system's share dialog with this file.
    pub fn share(&self) {
        let name = self.name.clone();
        Exports::share_file(self.url.clone(), file_name(&self.name), self.mime.clone()).then(move |answer| {
            if let Err(error) = answer {
                platform().show_error(&format!("{name} could not be shared: {error}"));
            }
        });
    }

    /// Lets the user choose where to keep a copy; `done` gets `false` if
    /// they do not.
    pub fn save(&self, done: impl FnOnce(Result<bool, String>) + 'static) {
        Exports::save_file(self.url.clone(), file_name(&self.name), self.mime.clone()).then(done);
    }
}

/// Opens the system's share dialog with a file, such as an export.
///
/// ```
/// use uxide::prelude::*;
///
/// fn export(rows: &[(String, f64)]) {
///     let lines: String = rows.iter().map(|(name, sum)| format!("{name},{sum}\n")).collect();
///     share_file("report.csv", "text/csv", lines);
/// }
/// ```
///
/// The file goes through memory, so this is for documents, not for films. A
/// browser that cannot share files downloads it.
pub fn share_file(name: &str, mime: &str, contents: impl Into<Vec<u8>>) {
    Exports::share(file_name(name), mime, Bytes(contents.into())).then(|answer| {
        if let Err(error) = answer {
            platform().show_error(&error);
        }
    });
}

/// Lets the user choose where to save a file. `done` gets `Ok(false)` when
/// they cancel. A browser downloads it without asking.
pub fn save_file(
    name: &str,
    mime: &str,
    contents: impl Into<Vec<u8>>,
    done: impl FnOnce(Result<bool, String>) + 'static,
) {
    Exports::save(file_name(name), mime, Bytes(contents.into())).then(done);
}
