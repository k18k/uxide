//! What a program does before it can use WinUI, and what works without it.

use windows_core::{PCWSTR, PWSTR};

use super::bindings::{
    AddPackageDependency, COINIT_APARTMENTTHREADED, CoInitializeEx, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetModuleHandleW, GetSystemMetrics, GetUserDefaultLocaleName, HKEY_CURRENT_USER, HWND, ICON_BIG, ICON_SMALL, IDYES,
    IMAGE_ICON, LoadImageW, MB_ICONERROR, MB_ICONQUESTION, MB_YESNO, MessageBoxW, PACKAGE_VERSION, REG_SZ,
    RegSetKeyValueW, SM_CXICON, SM_CXSMICON, SendMessageW, SetCurrentProcessExplicitAppUserModelID,
    SetProcessDpiAwarenessContext, TryCreatePackageDependency, WM_SETICON,
};

/// The versions of the Windows App Runtime that will do, the best one first. A new one with
/// another number stands beside the old ones on a computer.
const VERSIONS: [&str; 4] = ["2", "1.8", "1.7", "1.6"];

/// The best one of them, for the program that installs what others have made for Windows.
const PACKAGE: &str = "Microsoft.WindowsAppRuntime.2";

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
        "This app needs the Windows App Runtime, which is not on this computer: `winget install {PACKAGE}`, or \
         https://aka.ms/windowsappsdk. ({})",
        errors[0]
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

/// Installs the runtime, if the user wants that. Returns whether it is there now.
pub(super) fn install(message: &str) -> bool {
    let question = "This app needs the Windows App Runtime by Microsoft, which is not on this computer.\n\nInstall it \
                    now? That takes about a minute.";
    if !ask(message, question, MB_ICONQUESTION | MB_YESNO) {
        return false;
    }
    // It opens a window of its own that says how far it is.
    let done = std::process::Command::new("winget")
        .args(["install", "--exact", "--id", PACKAGE, "--source", "winget"])
        .args(["--accept-source-agreements", "--accept-package-agreements"])
        .status();
    let is_there = done.is_ok_and(|done| done.success());
    if !is_there {
        tell("The Windows App Runtime was not installed. It is at https://aka.ms/windowsappsdk too.");
    }
    is_there
}

/// Says why there is no window, to people with and without a terminal.
pub(super) fn tell(message: &str) {
    ask(message, message, MB_ICONERROR);
}

/// Writes to the terminal, or shows a box if nobody sees one. Returns whether the answer was yes.
fn ask(message: &str, question: &str, kind: i32) -> bool {
    eprintln!("uxide: {message}");
    // Somebody looks at the terminal then, and a test must not wait for a click.
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) || std::env::var_os("UXIDE_TEST").is_some() {
        return false;
    }
    let title = std::env::current_exe().ok().and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()));
    let (question, title) = (wide(question), wide(&title.unwrap_or_default()));
    // SAFETY: both texts end with a zero and outlive the call, and no window owns the message.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), PCWSTR(question.as_ptr()), PCWSTR(title.as_ptr()), kind as u32) == IDYES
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
    note(&format!("AppUserModelId\\{id}"), Some("DisplayName"), name);
}

/// Makes links with this scheme open this program, for this user. Each start does it: a folder with
/// an app is not installed, and people move it.
pub(super) fn register_links(scheme: &str, name: &str) {
    let Ok(program) = std::env::current_exe() else { return };
    note(scheme, None, &format!("URL:{name}"));
    note(scheme, Some("URL Protocol"), "");
    note(&format!("{scheme}\\shell\\open\\command"), None, &format!("\"{}\" \"%1\"", program.display()));
}

/// Writes a text to where Windows keeps what it knows of apps, for this user.
fn note(place: &str, key: Option<&str>, value: &str) {
    let (place, value) = (wide(&format!("Software\\Classes\\{place}")), wide(value));
    let key = key.map(wide);
    let key = key.as_ref().map_or(PCWSTR::null(), |key| PCWSTR(key.as_ptr()));
    let size = std::mem::size_of_val(&value[..]) as u32;
    // SAFETY: the texts end with a zero and outlive the call, and the size is the one of the value.
    let _ =
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(place.as_ptr()), key, REG_SZ, value.as_ptr().cast(), size) };
}

/// Gives a window the icon of the program, which `uxide` puts into it as the first one.
pub(super) fn set_icon(window: HWND) {
    for (kind, side) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: the number of a resource stands in the place of its name, as Windows wants it. The
        // icon is there for as long as the window, and without one nothing is set.
        unsafe {
            let (program, side) = (GetModuleHandleW(PCWSTR::null()), GetSystemMetrics(side));
            let icon = LoadImageW(program as _, PCWSTR(1 as _), IMAGE_ICON as u32, side, side, 0);
            if !icon.is_null() {
                SendMessageW(window, WM_SETICON as u32, kind as usize, icon as isize);
            }
        }
    }
}
