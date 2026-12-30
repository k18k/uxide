//! What goes out of the app: the clipboard, the share sheet and addresses.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use windows_core::{HSTRING, PCWSTR, factory, w};

use super::bindings::{
    Clipboard, DataPackage, DataTransferManager, HWND, IAppWindow, IDataTransferManagerInterop, IStorageItem, IWindow2,
    SW_SHOWNORMAL, ShellExecuteW, StorageFile,
};
use super::{base, did, shown};
use crate::platform::{guard, platform};

/// What the share sheet hands to the other program.
enum Shared {
    Text(String),
    File(StorageFile),
}

thread_local! {
    static SHARED: RefCell<Shared> = const { RefCell::new(Shared::Text(String::new())) };
    static LISTENS: Cell<bool> = const { Cell::new(false) };
}

/// The number of the window for the older functions of Windows.
pub(crate) fn window_handle() -> Option<HWND> {
    let own = did(base::<IWindow2>(&shown()?.window).AppWindow());
    let id = did(base::<IAppWindow>(&own).Id());
    Some(id.value as HWND)
}

pub(super) fn copy(text: &str) {
    let content = did(DataPackage::new());
    did(content.SetText(text));
    // Another program can have the clipboard open for a moment.
    if let Err(error) = Clipboard::SetContent(&content) {
        platform().show_error(&format!("The text could not be copied: {error}"));
    }
}

/// Opens the share sheet of Windows. It asks for the text once it is open.
pub(super) fn share(text: &str) {
    if let Err(error) = open_sheet(Shared::Text(text.to_string())) {
        platform().show_error(&format!("Windows cannot share this: {error}"));
    }
}

/// The same for a file.
pub(crate) fn share_file(path: PathBuf, done: Rc<dyn Fn(Result<(), String>)>) {
    crate::tasks::start(async move {
        // Windows wants its own strokes here.
        let path = path.to_string_lossy().replace('/', "\\");
        let shared = async { open_sheet(Shared::File(StorageFile::GetFileFromPathAsync(&path)?.await?)) };
        done(shared.await.map_err(|error| error.to_string()));
    });
}

fn open_sheet(shared: Shared) -> windows_core::Result<()> {
    let Some(window) = window_handle() else { return Ok(()) };
    SHARED.replace(shared);
    let manager = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    if !LISTENS.get() {
        // SAFETY: the window is there for as long as the app.
        let own: DataTransferManager = unsafe { manager.GetForWindow(window)? };
        own.DataRequested(|_, asked| {
            guard(|| {
                let Some(asked) = asked.as_ref() else { return };
                let data = did(did(asked.Request()).Data());
                // Without a title Windows opens nothing.
                did(did(data.Properties()).SetTitle(&crate::app_info().name));
                SHARED.with_borrow(|shared| match shared {
                    Shared::Text(text) => did(data.SetText(text)),
                    Shared::File(file) => {
                        let files = vec![Some(base::<IStorageItem>(file))];
                        // SAFETY: a file of Windows can be used from every thread.
                        let files = unsafe { windows_collections::IIterable::from_unchecked(files) };
                        did(data.SetStorageItemsReadOnly(&files));
                    }
                });
            });
        })?
        .into_token();
        LISTENS.set(true);
    }
    // SAFETY: the same.
    unsafe { manager.ShowShareUIForWindow(window) }.ok()
}

/// Opens an address with the program for it.
pub(super) fn open(url: &str) {
    // Windows would start any program that is named like this.
    let is_address = url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1 && scheme.chars().all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
    });
    let address = HSTRING::from(url);
    let nothing = PCWSTR::null();
    let window = window_handle().unwrap_or(std::ptr::null_mut());
    // SAFETY: the texts end with a zero and outlive the call.
    let opened =
        || unsafe { ShellExecuteW(window, w!("open"), PCWSTR(address.as_ptr()), nothing, nothing, SW_SHOWNORMAL) };
    /// What it returns when it worked is larger.
    const LAST_ERROR: usize = 32;
    if !is_address || opened() as usize <= LAST_ERROR {
        platform().show_error(&format!("{url} could not be opened"));
    }
}
