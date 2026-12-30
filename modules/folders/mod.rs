//! A folder that the user chooses once, with the right to read and write there later.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Backup() -> impl IntoView {
//!     let folder = signal(storage::get_json::<UserFolder>("folder"));
//!     let write = async |folder: UserFolder| {
//!         let written = Folders::write(folder, "backup.csv", Bytes::from("a,b".as_bytes()));
//!         if let Err(error) = written.or(|| Err("not here".into())).await {
//!             alert("Not written", &error);
//!         }
//!     };
//!     ux! {
//!         View {
//!             Button {
//!                 on_click: async move || {
//!                     if let Some(chosen) = Folders::pick().or(|| None).await {
//!                         storage::set_json("folder", &chosen);
//!                         folder.set(Some(chosen));
//!                     }
//!                 },
//!                 "Choose a folder"
//!             }
//!             if let Some(chosen) = folder.get() {
//!                 Text { text: format!("Backups go to {}", chosen.name()) }
//!                 Button { on_click: async move || write(chosen.clone()).await, "Write one now" }
//!             }
//!         }
//!     }
//! }
//! # let app = uxide::headless::Headless::mount(Backup);
//! # app.click("Choose a folder");
//! # app.reply_native("Folders.pick", UserFolder::from_url("file:///home/ada/My%20files"));
//! # assert_eq!(app.texts(), ["Backups go to My files"]);
//! ```
//!
//! A browser does not have it: say with `.or(…)` what happens there.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uxide_macros::native_module;

use crate::bytes::Bytes;

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Reads and writes in a folder that the user has chosen. Every name is that of a file directly in
/// the folder, without a `/`.
#[native_module(ios = "UxideFolders", android = "dev.uxide.Folders", gtk = gtk, windows = windows, mac)]
pub trait Folders {
    /// Asks the user for a folder. `None` if they changed their mind.
    fn pick() -> Option<UserFolder>;
    /// The files in it whose names have one of these ends, such as `".md"`; all files without any.
    /// Hidden files and other folders are left out.
    fn files(folder: UserFolder, ends: Vec<String>) -> Result<Vec<FolderFile>, String>;
    fn read(folder: UserFolder, name: String) -> Result<Bytes, String>;
    /// Writes a file, in place of an older one with this name. The old one stays whole until the
    /// new one is.
    fn write(folder: UserFolder, name: String, contents: Bytes) -> Result<(), String>;
    /// Fails if there is a file with the new name already.
    fn rename(folder: UserFolder, name: String, new_name: String) -> Result<(), String>;
    /// Moves a file to the trash of the system. Android has none for this, and neither has every
    /// place on an iPhone: there the file is gone.
    fn remove(folder: UserFolder, name: String) -> Result<(), String>;
    /// Tells when another program has changed something in the folder, or the app itself. On phones
    /// a change inside of a file is not always told; a new file, and one that is gone, always.
    fn changes(folder: UserFolder) -> Events<()>;
}

/// A folder from [`Folders::pick`]. Keep it in [`storage`](crate::storage) to use it after a
/// restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserFolder(String);

impl UserFolder {
    /// The folder at an address like `file:///home/ada/Notes`, for tests.
    pub fn from_url(url: impl Into<String>) -> Self {
        UserFolder(url.into())
    }

    pub fn url(&self) -> &str {
        &self.0
    }

    /// The last part, to show to the user.
    pub fn name(&self) -> String {
        let path = crate::router::decode(self.0.trim_end_matches('/'), false);
        let last = path.rsplit('/').next().unwrap_or_default();
        // Android writes `content://…/tree/primary:Notes`, with the disk before the folder.
        match last.split_once(':') {
            Some((disk, folder)) if self.0.starts_with("content:") => {
                if folder.is_empty() { disk } else { folder }.into()
            }
            _ => last.to_string(),
        }
    }
}

impl Serialize for UserFolder {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for UserFolder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(UserFolder)
    }
}

/// One file of [`Folders::files`].
#[derive(Debug, Clone, PartialEq)]
pub struct FolderFile {
    pub name: String,
    /// In bytes.
    pub size: u64,
    /// When it was written last, in milliseconds since 1970.
    pub changed: f64,
}

impl Serialize for FolderFile {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (&self.name, self.size, self.changed).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FolderFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (name, size, changed) = Deserialize::deserialize(deserializer)?;
        Ok(FolderFile { name, size, changed })
    }
}

#[cfg(test)]
mod tests {
    use super::UserFolder;

    #[test]
    fn a_folder_is_called_as_the_user_knows_it() {
        let name = |url: &str| UserFolder::from_url(url).name();
        assert_eq!(name("file:///home/ada/My%20files/"), "My files");
        assert_eq!(name("file:///home/ada/a:b"), "a:b");
        let android = "content://com.android.externalstorage.documents/tree/";
        assert_eq!(name(&format!("{android}primary%3ADocuments%2FNotes")), "Notes");
        assert_eq!(name(&format!("{android}primary%3ADocuments")), "Documents");
        assert_eq!(name(&format!("{android}1A2B-3C4D%3A")), "1A2B-3C4D");
    }
}
