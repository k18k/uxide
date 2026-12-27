//! What an app with patchable components uses. The same source is compiled twice: into the
//! app, and into the package that a patch can replace.
//!
//! ```ignore
//! use patch::component;
//!
//! #[component(patchable)]
//! fn Offer(name: String, count: Signal<u32>, on_buy: Rc<dyn Fn(u32)>) -> impl IntoView { … }
//!
//! /// Stays in the app, also when `Offer` uses it.
//! #[component(native)]
//! fn Stars(value: Signal<f64>) -> impl IntoView { … }
//! ```

#[cfg(not(target_os = "wasi"))]
pub use base::{Base, Entry, Given, Props as Gift, install, package};
#[cfg(target_os = "wasi")]
pub use package::{Gift, Props as Given, mount, tell_shape};
pub use patch_macros::component;
pub use protocol::{shape_of, write};

#[doc(hidden)]
#[macro_export]
macro_rules! both {
    ($($item:item)*) => { $($item)* };
}

/// Bytes from the other side. Their shape was compared before anything ran.
#[doc(hidden)]
pub fn known<T: serde::de::DeserializeOwned>(bytes: Vec<u8>) -> T {
    protocol::read(&bytes).expect("both sides have the same shape")
}
