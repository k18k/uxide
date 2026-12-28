//! Codes before the camera, read by ZBar.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void};
use std::rc::Rc;

use super::ScannedCode;
use crate::linux::gstreamer::Picture;
use crate::linux::library::library;
use crate::module::Reply;

type Object = *mut c_void;

library!(ZBar, "libzbar.so.0", {
    fn zbar_image_scanner_create() -> Object;
    fn zbar_image_scanner_destroy(Object);
    fn zbar_image_scanner_set_config(Object, c_int, c_int, c_int) -> c_int;
    fn zbar_image_create() -> Object;
    fn zbar_image_destroy(Object);
    fn zbar_image_set_format(Object, c_ulong);
    fn zbar_image_set_size(Object, c_uint, c_uint);
    fn zbar_image_set_data(Object, *const c_void, c_ulong, *const c_void);
    fn zbar_scan_image(Object, Object) -> c_int;
    fn zbar_image_first_symbol(Object) -> Object;
    fn zbar_symbol_next(Object) -> Object;
    fn zbar_symbol_get_type(Object) -> c_int;
    fn zbar_symbol_get_data(Object) -> *const c_char;
});

/// The kinds that ZBar knows, with its numbers for them. It cannot read `datamatrix`, `pdf417` and
/// `aztec`.
const KINDS: [(&str, c_int); 9] = [
    ("qr", 64),
    ("ean13", 13),
    ("ean8", 8),
    ("upce", 9),
    ("code128", 128),
    ("code39", 39),
    ("code93", 93),
    ("itf", 25),
    ("codabar", 38),
];

struct Reader {
    bar: &'static ZBar,
    scanner: Object,
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: `new` has made it, and nothing uses it any more.
        unsafe { (self.bar.zbar_image_scanner_destroy)(self.scanner) }
    }
}

impl Reader {
    fn new(kinds: &[&str]) -> Result<Reader, String> {
        let bar = ZBar::get()?;
        let known = || KINDS.iter().filter(|(name, _)| kinds.is_empty() || kinds.contains(name));
        if known().next().is_none() {
            return Err(format!("Codes of the kind {} cannot be read on Linux", kinds.join(", ")));
        }
        // SAFETY: the numbers are those of `zbar.h`: 0 stands for all kinds and for "enable".
        let scanner = unsafe {
            let scanner = (bar.zbar_image_scanner_create)();
            (bar.zbar_image_scanner_set_config)(scanner, 0, 0, 0);
            for (_, kind) in known() {
                (bar.zbar_image_scanner_set_config)(scanner, *kind, 0, 1);
            }
            scanner
        };
        Ok(Reader { bar, scanner })
    }

    fn read(&self, picture: &Picture) -> Option<ScannedCode> {
        let line = picture.bytes.len() / picture.height as usize;
        let gray: Vec<u8> = picture
            .bytes
            .chunks_exact(line)
            .flat_map(|line| line[..picture.width as usize * 4].as_chunks::<4>().0)
            .map(|point| ((u32::from(point[0]) * 77 + u32::from(point[1]) * 150 + u32::from(point[2]) * 29) >> 8) as u8)
            .collect();
        let bar = self.bar;
        // SAFETY: the image only borrows the bytes, which live longer than it, and has one of them
        // for each point, as its format `Y800` says. The texts of a symbol are copied before it goes.
        unsafe {
            let image = (bar.zbar_image_create)();
            (bar.zbar_image_set_format)(image, c_ulong::from(u32::from_le_bytes(*b"Y800")));
            (bar.zbar_image_set_size)(image, picture.width as c_uint, picture.height as c_uint);
            (bar.zbar_image_set_data)(image, gray.as_ptr().cast(), gray.len() as c_ulong, std::ptr::null());
            (bar.zbar_scan_image)(self.scanner, image);
            let mut found = None;
            let mut symbol = (bar.zbar_image_first_symbol)(image);
            while !symbol.is_null() && found.is_none() {
                let kind = (bar.zbar_symbol_get_type)(symbol);
                let text = (bar.zbar_symbol_get_data)(symbol);
                if let Some((name, _)) = KINDS.iter().find(|(_, number)| *number == kind)
                    && !text.is_null()
                {
                    let text = CStr::from_ptr(text).to_string_lossy().into_owned();
                    found = Some(ScannedCode { text, kind: name.to_string() });
                }
                symbol = (bar.zbar_symbol_next)(symbol);
            }
            (bar.zbar_image_destroy)(image);
            found
        }
    }
}

pub(super) fn scan(hint: String, reply: Reply<Result<Option<ScannedCode>, String>>) {
    scan_only(hint, &[], reply);
}

pub(super) fn scan_only(
    hint: String,
    kinds: &'static [&'static str],
    reply: Reply<Result<Option<ScannedCode>, String>>,
) {
    let reader = match Reader::new(kinds) {
        Ok(reader) => reader,
        Err(reason) => return reply(Err(reason)),
    };
    let found = Rc::new(RefCell::new(None));
    let seen = found.clone();
    let look = move |picture: &Picture| {
        let code = reader.read(picture);
        let is_found = code.is_some();
        seen.replace(code);
        is_found
    };
    crate::camera::linux::open(&hint, false, look, move |answer| {
        reply(match answer {
            Some(Err(reason)) => Err(reason),
            _ => Ok(found.take()),
        });
    });
}
