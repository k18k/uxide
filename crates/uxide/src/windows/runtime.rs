//! What a program does before it can use WinUI, and what works without it.

use windows_core::{PCWSTR, PWSTR};

use super::bindings::{
    AddPackageDependency, COINIT_APARTMENTTHREADED, CoInitializeEx, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetUserDefaultLocaleName, HKEY_CURRENT_USER, MB_ICONERROR, MessageBoxW, PACKAGE_VERSION, REG_SZ, RegSetKeyValueW,
    SetCurrentProcessExplicitAppUserModelID, SetProcessDpiAwarenessContext, TryCreatePackageDependency,
};

/// The versions of the Windows App Runtime that will do, the best one first. A new one with
/// another number stands beside the old ones on a computer.
const VERSIONS: [&str; 4] = ["2", "1.8", "1.7", "1.6"];

/// Text as Windows takes it.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Gets this program ready for WinUI, or says why it cannot be.
pub(super) fn start() -> Result<(), String> {
    // SAFETY: nothing has a window yet, and nothing has used COM on this thread. Whoever has set
    // one of the two before, such as a manifest, keeps what they chose.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED as u32);
    }
    let errors: Vec<_> = VERSIONS.iter().map_while(|version| add(version).err()).collect();
    if errors.len() < VERSIONS.len() {
        return Ok(());
    }
    Err(format!(
        "This app needs the Windows App Runtime, which is not on this computer. Install version {} from \
         https://aka.ms/windowsappsdk and start the app again. ({})",
        VERSIONS[0], errors[0]
    ))
}

/// Adds a version of the runtime to the libraries that this process finds, until it ends.
fn add(version: &str) -> windows_core::Result<()> {
    let family = wide(&format!("Microsoft.WindowsAppRuntime.{version}_8wekyb3d8bbwe"));
    let mut id = PWSTR::null();
    let (mut context, mut name) = (std::ptr::null_mut(), PWSTR::null());
    // SAFETY: the text ends with a zero and outlives the calls, and the places for the answers are
    // valid. The zeros are the usual choice everywhere: this user, this processor, for as long as
    // the process runs. The two texts that come back are a few bytes, once, and are not given back.
    unsafe {
        let (user, any) = (std::ptr::null_mut(), PACKAGE_VERSION::default());
        TryCreatePackageDependency(user, PCWSTR(family.as_ptr()), any, 0, 0, PCWSTR::null(), 0, &mut id).ok()?;
        AddPackageDependency(PCWSTR(id.0), 0, 0, &mut context, &mut name).ok()
    }
}

/// Says why there is no window, to people with and without a terminal.
pub(super) fn tell(message: &str) {
    eprintln!("uxide: {message}");
    // Somebody looks at the terminal then, and a test must not wait for a click.
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) || std::env::var_os("UXIDE_TEST").is_some() {
        return;
    }
    let title = std::env::current_exe().ok().and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()));
    let (message, title) = (wide(message), wide(&title.unwrap_or_default()));
    // SAFETY: both texts end with a zero and outlive the call, and no window owns the message.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), PCWSTR(message.as_ptr()), PCWSTR(title.as_ptr()), MB_ICONERROR as u32);
    }
}

/// The language that the user has chosen, such as `pl-PL`.
pub(super) fn language() -> String {
    // The most that Windows writes.
    let mut name = [0_u16; 85];
    // SAFETY: the place is as long as the call says.
    let length = unsafe { GetUserDefaultLocaleName(PWSTR(name.as_mut_ptr()), name.len() as i32) };
    // It counts the zero at the end too.
    let name = String::from_utf16_lossy(&name[..usize::try_from(length - 1).unwrap_or(0)]);
    if name.is_empty() { "en".to_string() } else { name }
}

/// Says which app this is, so that the taskbar does not take it for another one. Before the window.
pub(super) fn identify(id: &str) {
    let id = wide(id);
    // SAFETY: the text ends with a zero and outlives the call. Without it only the taskbar differs.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr())) };
}

/// Notes the name of the app for this user. Windows shows it in notifications, and shows none of an
/// app that it does not know.
pub(super) fn register(id: &str, name: &str) {
    let (place, name) = (wide(&format!("Software\\Classes\\AppUserModelId\\{id}")), wide(name));
    let size = std::mem::size_of_val(&name[..]) as u32;
    let what = windows_core::w!("DisplayName");
    // SAFETY: the texts end with a zero and outlive the call, and the size is the one of the name.
    let _ = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(place.as_ptr()), what, REG_SZ, name.as_ptr().cast(), size)
    };
}
