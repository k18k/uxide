//! One program for each app: a second start hands its links to the first one and ends. Browsers and
//! mail programs open links by starting the app with them.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use windows_core::PCWSTR;

use super::bindings::{
    AllowSetForegroundWindow, COPYDATASTRUCT, CloseHandle, CreateMutexW, CreateWindowExW, DefWindowProcW,
    ERROR_ALREADY_EXISTS, FindWindowExW, GetLastError, GetModuleHandleW, GetWindowThreadProcessId, HWND, HWND_MESSAGE,
    LPARAM, LRESULT, RegisterClassW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA, WNDCLASSW, WPARAM,
};
use super::{come_to_front, soon, wide};
use crate::platform::guard;

/// How a link starts, and who gets it.
type Waits = (String, Rc<dyn Fn(String)>);

thread_local! {
    static LINKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WAITS: RefCell<Option<Waits>> = const { RefCell::new(None) };
}

/// Marks what this framework sends: other programs may send something of their own.
const LINKS_COME: usize = 0x7578_6964;

/// Links that start like this are not for the screens of the app for now: signing in waits for one.
pub(crate) fn wait_for(waits: Option<Waits>) {
    WAITS.set(waits);
}

/// Whether the app runs already. It has the links of this start then, and this one has to end.
pub(super) fn are_taken() -> bool {
    let links: Vec<String> = std::env::args().skip(1).filter(|argument| argument.contains("://")).collect();
    // Tests start one app several times, also at the same time.
    let name = wide(&format!("uxide:{}", crate::app_info().id));
    if std::env::var_os("UXIDE_TEST").is_none() && is_another_there(&name, &links.join("\n")) {
        return true;
    }
    LINKS.with_borrow_mut(|all| all.extend(links));
    listen(&name);
    false
}

fn is_another_there(name: &[u16], links: &str) -> bool {
    // The first one may be about to open its window, or to end.
    for _ in 0..50 {
        // SAFETY: the name ends with a zero and outlives the calls. The handle of the only program
        // stays open until it ends, which is what tells the others about it.
        unsafe {
            let own = CreateMutexW(std::ptr::null_mut(), false.into(), PCWSTR(name.as_ptr()));
            if own.is_null() || GetLastError() != ERROR_ALREADY_EXISTS as u32 {
                return false;
            }
            let _ = CloseHandle(own);
        }
        if send(name, links) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Gives the links to the first program, and lets it come to the front.
fn send(name: &[u16], links: &str) -> bool {
    /// In milliseconds.
    const LONGEST: u32 = 5000;
    let none = std::ptr::null_mut();
    let data = COPYDATASTRUCT { dwData: LINKS_COME, cbData: links.len() as u32, lpData: links.as_ptr() as _ };
    // SAFETY: the name ends with a zero, and everything outlives the calls. The other program gets
    // a copy of the text, which Windows makes.
    unsafe {
        let window = FindWindowExW(HWND_MESSAGE, none, PCWSTR(name.as_ptr()), PCWSTR::null());
        if window.is_null() {
            return false;
        }
        let mut program = 0;
        GetWindowThreadProcessId(window, &mut program);
        let _ = AllowSetForegroundWindow(program);
        let (message, how, mut answer) = (WM_COPYDATA as u32, SMTO_ABORTIFHUNG as u32, 0);
        SendMessageTimeoutW(window, message, 0, &raw const data as LPARAM, how, LONGEST, &mut answer) != 0
    }
}

/// Makes a window that nobody sees, for what other starts send.
fn listen(name: &[u16]) {
    let none = std::ptr::null_mut();
    // SAFETY: the name ends with a zero and outlives the calls, `hear` has the signature that
    // Windows wants, and the zeros are the usual choice. The window ends with the program.
    unsafe {
        let program = GetModuleHandleW(PCWSTR::null());
        let name = PCWSTR(name.as_ptr());
        let class =
            WNDCLASSW { lpfnWndProc: Some(hear), hInstance: program as _, lpszClassName: name, ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(0, name, PCWSTR::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, none as _, program as _, none as _);
    }
}

unsafe extern "system" fn hear(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if message != WM_COPYDATA as u32 {
        // SAFETY: these are the values that Windows has called this with.
        return unsafe { DefWindowProcW(window, message, first, second) };
    }
    // SAFETY: with this message Windows gives a pointer that is valid until this returns.
    let Some(data) = (unsafe { (second as *const COPYDATASTRUCT).as_ref() }) else { return 0 };
    if data.dwData != LINKS_COME {
        return 0;
    }
    if !data.lpData.is_null() {
        // SAFETY: the same, and the size stands beside it.
        let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
        let links = String::from_utf8_lossy(bytes);
        LINKS.with_borrow_mut(|all| all.extend(links.lines().map(str::to_string)));
    }
    // The other program waits for this to return.
    soon(|| {
        come_to_front();
        follow();
    });
    1
}

/// Opens the links that have come.
pub(super) fn follow() {
    for link in LINKS.take() {
        let waiting = WAITS.with_borrow(|waiting| {
            waiting.as_ref().filter(|(start, _)| link.starts_with(start.as_str())).map(|(_, run)| run.clone())
        });
        guard(|| match waiting {
            Some(run) => run(link),
            None => {
                crate::router::open_link(&link);
            }
        });
    }
}
