//! What goes out of the app: the clipboard, the share sheet and addresses.

use std::cell::{Cell, RefCell};

use windows_core::{HSTRING, PCWSTR, factory, w};

use super::bindings::{
    Clipboard, DataPackage, DataTransferManager, HWND, IAppWindow, IDataTransferManagerInterop, IWindow2,
    SW_SHOWNORMAL, ShellExecuteW,
};
use super::{base, did, shown};
use crate::platform::{guard, platform};

thread_local! {
    static SHARED: RefCell<String> = const { RefCell::new(String::new()) };
    static LISTENS: Cell<bool> = const { Cell::new(false) };
}

/// The number of the window for the older functions of Windows.
fn window() -> Option<HWND> {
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
    SHARED.replace(text.to_string());
    let Some(window) = window() else { return };
    if let Err(error) = open_sheet(window) {
        platform().show_error(&format!("Windows cannot share this: {error}"));
    }
}

fn open_sheet(window: HWND) -> windows_core::Result<()> {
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
                did(data.SetText(&SHARED.with_borrow(Clone::clone)));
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
    let window = window().unwrap_or(std::ptr::null_mut());
    // SAFETY: the texts end with a zero and outlive the call.
    let opened =
        || unsafe { ShellExecuteW(window, w!("open"), PCWSTR(address.as_ptr()), nothing, nothing, SW_SHOWNORMAL) };
    /// What it returns when it worked is larger.
    const LAST_ERROR: usize = 32;
    if !is_address || opened() as usize <= LAST_ERROR {
        platform().show_error(&format!("{url} could not be opened"));
    }
}
