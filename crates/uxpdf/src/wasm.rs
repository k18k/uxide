//! What the functions that `generators!` exports from a module do. The JavaScript
//! file next to the module calls them; `module.js` is its source.

use std::cell::RefCell;

use crate::Generator;

thread_local! {
    /// The document, or why there is none.
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The name of a document with a line break after it, for the section that
/// `uxpdf build wasm` reads.
pub const fn label<const LENGTH: usize>(name: &str) -> [u8; LENGTH] {
    let mut label = [b'\n'; LENGTH];
    let mut at = 0;
    while at < name.len() {
        label[at] = name.as_bytes()[at];
        at += 1;
    }
    label
}

/// Room for the input. `make` takes it back.
pub fn room(length: usize) -> *mut u8 {
    Box::into_raw(vec![0_u8; length].into_boxed_slice()).cast()
}

/// Takes random bytes for passwords, which a module has no source of.
///
/// # Safety
/// `bytes` comes from `room` with the same length, and is not used again.
pub unsafe fn seed(bytes: *mut u8, length: usize) {
    // SAFETY: the caller promises that this is the box from `room`.
    crate::seed(&unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(bytes, length)) });
}

/// Makes the document. 0 is success, 1 an error.
///
/// # Safety
/// `input` comes from `room` with the same length, and is not used again.
pub unsafe fn make(generator: &Generator, input: *mut u8, length: usize) -> u32 {
    // A panic ends the call, but the message can still be read.
    std::panic::set_hook(Box::new(|panic| {
        let why = panic.to_string();
        ANSWER.with(|answer| {
            if let Ok(mut answer) = answer.try_borrow_mut() {
                *answer = why.into_bytes();
            }
        });
    }));
    // SAFETY: the caller promises that this is the box from `room`.
    let input = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(input, length)) }.into_vec();
    let made = (generator.make)(input).and_then(|pdf| pdf.bytes());
    let (code, bytes) = match made {
        Ok(bytes) => (0, bytes),
        Err(error) => (1, error.to_string().into_bytes()),
    };
    ANSWER.set(bytes);
    code
}

/// Leaves an answer that a module made in its own way.
pub fn say(bytes: Vec<u8>) {
    ANSWER.set(bytes);
}

pub fn answer() -> *const u8 {
    ANSWER.with_borrow(|answer| answer.as_ptr())
}

pub fn length() -> usize {
    ANSWER.with_borrow(Vec::len)
}

/// Gives the memory of the answer back.
pub fn done() {
    ANSWER.take();
}
