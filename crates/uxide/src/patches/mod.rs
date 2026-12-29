//! Components that can be replaced without a new version in the stores.
//!
//! One marked with `#[component(patchable)]` is compiled into the app and, once more, into a
//! *package*: WebAssembly that the app runs in an interpreter. A *patch* is a newer package.
//! Everything else of an app stays native, also inside of a patchable component. Needs the
//! feature `patchable`; without it nothing of this is in an app, except the few hooks in
//! [`inside`].

#[doc(hidden)]
pub mod inside;

#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
mod base;
#[cfg(feature = "patchable")]
mod offer;
#[cfg(all(feature = "patchable", target_os = "wasi"))]
mod package;
#[cfg(target_os = "wasi")]
pub(crate) use package::measure_text;
#[cfg(all(feature = "patchable", any(not(target_family = "wasm"), target_os = "wasi")))]
mod protocol;
#[cfg(all(feature = "patchable", any(not(target_family = "wasm"), target_os = "wasi")))]
mod shape;
#[cfg(all(feature = "patchable", any(not(target_family = "wasm"), target_os = "wasi")))]
mod wire;

#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
#[doc(hidden)]
pub use base::{
    Base, Carried, Entry, Given, Preview, Props as Gift, UXIDE, WHOLE, carry, describe, install, keep_in, package,
};

#[cfg(feature = "patchable")]
pub use offer::{apply_patch, patch_ready};
#[cfg(all(feature = "patchable", target_os = "wasi"))]
#[doc(hidden)]
pub use package::{Gift, Props as Given, launched, mount, tell_shape};
#[cfg(all(feature = "patchable", any(not(target_family = "wasm"), target_os = "wasi")))]
#[doc(hidden)]
pub use {shape::shape_of, wire::write};

/// Bytes from the other side. Their shape was compared before anything ran.
#[cfg(all(feature = "patchable", any(not(target_family = "wasm"), target_os = "wasi")))]
#[doc(hidden)]
pub fn known<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> T {
    wire::read(bytes).expect("both sides have the same shape")
}

/// Code of `#[uxide::main]` that only an app with packages has.
#[doc(hidden)]
#[macro_export]
#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
macro_rules! with_patches {
    ($($code:tt)*) => { $($code)* };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(all(feature = "patchable", not(target_family = "wasm"))))]
macro_rules! with_patches {
    ($($code:tt)*) => {};
}

/// What `#[component(patchable)]` and `#[component(native)]` write, for where they are
/// compiled: into a package, into an app that has packages, or into one for the web, which
/// always loads its newest version.
#[doc(hidden)]
#[macro_export]
#[cfg(all(feature = "patchable", target_os = "wasi"))]
macro_rules! patched {
    (package { $($package:tt)* } app { $($app:tt)* } alone { $($alone:tt)* }) => { $($package)* };
}

#[doc(hidden)]
#[macro_export]
#[cfg(all(feature = "patchable", not(target_family = "wasm")))]
macro_rules! patched {
    (package { $($package:tt)* } app { $($app:tt)* } alone { $($alone:tt)* }) => { $($app)* };
}

#[doc(hidden)]
#[macro_export]
#[cfg(all(feature = "patchable", target_family = "wasm", not(target_os = "wasi")))]
macro_rules! patched {
    (package { $($package:tt)* } app { $($app:tt)* } alone { $($alone:tt)* }) => { $($alone)* };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "patchable"))]
macro_rules! patched {
    (package { $($package:tt)* } app { $($app:tt)* } alone { $($alone:tt)* }) => {
        ::core::compile_error!(
            "`patchable` needs a feature of Uxide: write `uxide = { version = \"…\", features = [\"patchable\"] }` in Cargo.toml"
        );
        $($alone)*
    };
}
