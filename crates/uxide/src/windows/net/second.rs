//! The second HTTP client of Windows. The first one does not reach a few servers that this one, and
//! every browser, does reach. Both check certificates in the same way.

use std::ffi::c_void;

use windows_core::{BOOL, Error, PCWSTR, Result};

use crate::platform::{Request, Response};
use crate::windows::bindings::{
    Uri, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
};
use crate::windows::wide;

/// Something of WinHTTP that is open.
struct Open(*mut c_void);

impl Open {
    fn new(handle: *mut c_void) -> Result<Open> {
        if handle.is_null() { Err(Error::from_thread()) } else { Ok(Open(handle)) }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened, and nobody closes it but this.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn sure(done: BOOL) -> Result<()> {
    if done.as_bool() { Ok(()) } else { Err(Error::from_thread()) }
}

/// Sends a request and waits for the whole answer: for a thread in the background.
pub(super) fn send(Request { method, url, headers, body }: &Request) -> Result<Response> {
    let address = Uri::CreateUri(url)?;
    let secure = if address.SchemeName()? == "https" { WINHTTP_FLAG_SECURE } else { 0 };
    let (host, method) = (wide(&address.Host()?.to_string()), wide(method));
    let path = wide(&format!("{}{}", address.Path()?, address.Query()?));
    // Whoever writes the headers of a request must not be able to add another line.
    let lines = headers.iter().map(|(name, value)| format!("{name}: {}\r\n", value.replace(['\r', '\n'], " ")));
    let headers: Vec<u16> = lines.collect::<String>().encode_utf16().collect();
    let body = body.as_deref().unwrap_or_default();
    let none = PCWSTR::null();
    // SAFETY: all texts end with a zero, but for the headers, whose length is given. Everything
    // outlives the calls, which wait until they are done, and the sizes are those of the places.
    unsafe {
        let session = Open::new(WinHttpOpen(none, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY as u32, none, none, 0))?;
        let connection = Open::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), address.Port()? as u16, 0))?;
        let (method, path) = (PCWSTR(method.as_ptr()), PCWSTR(path.as_ptr()));
        let request = WinHttpOpenRequest(connection.0, method, path, none, none, std::ptr::null_mut(), secure as u32);
        let request = Open::new(request)?;
        let (text, length) = if headers.is_empty() { (none, 0) } else { (PCWSTR(headers.as_ptr()), headers.len()) };
        let size = body.len() as u32;
        sure(WinHttpSendRequest(request.0, text, length as u32, body.as_ptr() as *mut _, size, size, 0))?;
        sure(WinHttpReceiveResponse(request.0, std::ptr::null_mut()))?;

        let (mut status, mut size, start) = (0_u32, 4_u32, std::ptr::null_mut());
        let what = (WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER) as u32;
        sure(WinHttpQueryHeaders(request.0, what, none, (&raw mut status).cast(), &mut size, start))?;
        // The first call says how much space the second one needs, in bytes.
        let (what, mut size) = (WINHTTP_QUERY_RAW_HEADERS_CRLF as u32, 0_u32);
        let _ = WinHttpQueryHeaders(request.0, what, none, std::ptr::null_mut(), &mut size, start);
        let mut lines = vec![0_u16; size.div_ceil(2) as usize];
        sure(WinHttpQueryHeaders(request.0, what, none, lines.as_mut_ptr().cast(), &mut size, start))?;
        let lines = String::from_utf16_lossy(&lines[..(size / 2) as usize]);
        // The first line is the one with the status.
        let headers = lines.lines().skip(1).filter_map(|line| line.split_once(':'));
        let headers = headers.map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_string())).collect();

        let (mut body, mut part) = (Vec::new(), vec![0_u8; 64 * 1024]);
        loop {
            let mut read = 0;
            sure(WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&part[..read as usize]);
        }
        Ok(Response { status: status as u16, headers, body })
    }
}
