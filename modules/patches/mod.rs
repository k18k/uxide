//! The part of patches that the system does: checking who made one. So Uxide needs no
//! cryptography of its own. The rest is in `crates/uxide/src/patches`.

use uxide_macros::native_module;

#[native_module(ios = "UxidePatches", android = "dev.uxide.Patches")]
pub(crate) trait Seals {
    /// Whether one of the signatures was made for this text with one of the keys: ECDSA on
    /// the curve P-256 with SHA-256, all in Base64.
    fn fit(text: String, signatures: Vec<String>, keys: Vec<String>) -> bool;
    /// The SHA-256 of a file, in hexadecimal digits.
    fn hash(file: String) -> String;
}
