//! The dialogs of Windows for files and folders.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use uxv::{Json, json};
use windows_core::{Interface, PCWSTR, PWSTR, w};

use crate::module::Reply;
use crate::platform::platform;
use crate::tasks::background;
use crate::windows::bindings::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COMDLG_FILTERSPEC, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
    HKEY_CLASSES_ROOT, IFileDialog, RRF_RT_REG_SZ, RegGetValueW, SIGDN_FILESYSPATH,
};
use crate::windows::net::address_of;
use crate::windows::{aside, wide};

/// What the user chooses.
pub(crate) enum Wanted {
    File,
    Photo,
    Folder,
    /// A place for a new file, with a name to begin with.
    Place(String),
}

/// Opens a dialog; `done` gets the path, or nothing if the user has closed it.
pub(crate) fn choose(wanted: Wanted, done: impl FnOnce(Option<PathBuf>) + 'static) {
    // A number, because a pointer does not go to another thread.
    let window = crate::windows::window_handle().map_or(0, |window| window as usize);
    // The dialog has a loop of its own for messages. In that of WinUI other handlers would run
    // before this one is done.
    aside(
        move || {
            // SAFETY: the thread is new, and what `ask` makes is gone before the second call.
            unsafe {
                let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
                let chosen = ask(&wanted, window as *mut c_void);
                CoUninitialize();
                chosen
            }
        },
        move |chosen: windows_core::Result<Option<PathBuf>>| {
            done(chosen.unwrap_or_else(|error| {
                platform().show_error(&format!("The dialog for files cannot be opened: {error}"));
                None
            }));
        },
    );
}

/// # Safety
///
/// The thread has to be one with COM, and `window` null or a window.
unsafe fn ask(wanted: &Wanted, window: *mut c_void) -> windows_core::Result<Option<PathBuf>> {
    /// What the dialog answers when the user closes it.
    const CLOSED: i32 = 0x8007_04C7_u32 as i32;
    let kind = if matches!(wanted, Wanted::Place(_)) { FileSaveDialog } else { FileOpenDialog };
    let mut made = null_mut();
    // SAFETY: the places for the answers are valid, the texts end with a zero and outlive the calls,
    // and what Windows gives is taken over once.
    unsafe {
        CoCreateInstance(&kind, null_mut(), CLSCTX_INPROC_SERVER as u32, &IFileDialog::IID, &mut made).ok()?;
        let dialog = IFileDialog::from_raw(made);
        let mut options = 0;
        dialog.GetOptions(&mut options).ok()?;
        options |= FOS_FORCEFILESYSTEM as u32;
        match wanted {
            Wanted::File => {}
            Wanted::Folder => options |= FOS_PICKFOLDERS as u32,
            Wanted::Photo => {
                let ends = w!("*.jpg;*.jpeg;*.png;*.gif;*.webp;*.bmp;*.heic;*.heif;*.avif;*.tif;*.tiff");
                // Under its name in the language of the user Windows shows the ends alone.
                dialog.SetFileTypes(1, &COMDLG_FILTERSPEC { pszName: ends, pszSpec: ends }).ok()?;
            }
            Wanted::Place(name) => {
                options |= FOS_OVERWRITEPROMPT as u32;
                let end = Path::new(name).extension().map(|end| end.to_string_lossy().into_owned());
                if let Some(end) = end {
                    // Without a kind of file the end goes when somebody types another name.
                    let (title, spec, end) = (wide(&format!("*.{end}")), wide(&format!("*.{end}")), wide(&end));
                    let kind = COMDLG_FILTERSPEC { pszName: PCWSTR(title.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) };
                    dialog.SetFileTypes(1, &kind).ok()?;
                    dialog.SetDefaultExtension(PCWSTR(end.as_ptr())).ok()?;
                }
                dialog.SetFileName(PCWSTR(wide(name).as_ptr())).ok()?;
            }
        }
        dialog.SetOptions(options).ok()?;
        let answer = dialog.Show((!window.is_null()).then_some(window.cast()));
        if answer.0 == CLOSED {
            return Ok(None);
        }
        answer.ok()?;
        let mut path = PWSTR::null();
        dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH, &mut path).ok()?;
        let chosen = path.to_hstring().to_os_string();
        CoTaskMemFree(path.0.cast());
        Ok(Some(chosen.into()))
    }
}

/// The kind of a file, as the programs on this computer have told Windows for its end.
pub(crate) fn mime_of(path: &Path) -> String {
    let Some(end) = path.extension() else { return String::new() };
    let key = wide(&format!(".{}", end.to_string_lossy()));
    let mut text = [0u16; 128];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the texts end with a zero, and the place for the answer has the size given with it.
    let answer = unsafe {
        let (key, place) = (PCWSTR(key.as_ptr()), text.as_mut_ptr().cast());
        RegGetValueW(HKEY_CLASSES_ROOT, key, w!("Content Type"), RRF_RT_REG_SZ as u32, null_mut(), place, &mut size)
    };
    let length = text.iter().position(|letter| *letter == 0).unwrap_or_default();
    if answer == 0 { String::from_utf16_lossy(&text[..length]) } else { String::new() }
}

/// Tells about a file what an app wants to know. The answer has the shape that the other
/// platforms send.
pub(crate) fn describe(path: Option<PathBuf>, reply: Reply<Option<Json<'static>>>) {
    let Some(path) = path else { return reply(None) };
    crate::tasks::start(async move {
        let about = background(move || {
            let size = std::fs::metadata(&path).map_err(|error| error.to_string())?.len();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Ok(json!({ "url": address_of(&path), "name": name, "mime": mime_of(&path), "size": size }))
        });
        reply(match about.await {
            Ok(about) => Some(about),
            Err(error) => {
                let error: String = error;
                platform().show_error(&format!("The file could not be opened: {error}"));
                None
            }
        });
    });
}

pub(super) fn pick_file(reply: Reply<Option<Json<'static>>>) {
    choose(Wanted::File, move |path| describe(path, reply));
}
