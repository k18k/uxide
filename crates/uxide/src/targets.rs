//! What a component is for, and what is there on the other targets.
//!
//! A component says in `#[component(…)]` which targets it satisfies. The compiler refuses it
//! everywhere else, unless `else` says what takes its place:
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component(ios, android)]
//! fn Shake() -> impl IntoView {
//!     ux! { Text { "Shake the phone to undo" } }
//! }
//!
//! #[component(not(web))]
//! fn Backup() -> impl IntoView {
//!     ux! { Button { on_click: || {}, "Write a backup" } }
//! }
//!
//! #[component]
//! fn Help() -> impl IntoView {
//!     ux! {
//!         View {
//!             Shake {} else { Text { "Press Ctrl+Z to undo" } }
//!             Backup {} else {}
//!         }
//!     }
//! }
//! # // Tests stand for every target.
//! # assert_eq!(uxide::headless::Headless::mount(Help).texts(), ["Shake the phone to undo"]);
//! ```
//!
//! What takes the place may have targets of its own, as long as one of the two fits:
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component(gtk)]
//! fn Desk() -> impl IntoView {
//!     ux! { Text { "Desk" } }
//! }
//!
//! #[component(not(gtk))]
//! fn Pocket() -> impl IntoView {
//!     ux! { Text { "Pocket" } }
//! }
//!
//! #[component]
//! fn App() -> impl IntoView {
//!     ux! { Desk {} else { View { Pocket {} } } }
//! }
//! # assert_eq!(uxide::headless::Headless::mount(App).texts(), ["Desk"]);
//! ```
//!
//! Only what is for the target is compiled and gets into the app.

use std::marker::PhantomData;

use crate::view::{IntoView, Node};

/// What a component returns on a target that it is not for. It is no view, so using it is an error,
/// and `else` in `ux!` takes its place.
pub struct NotForThisTarget<Component>(PhantomData<Component>);

impl<Component> NotForThisTarget<Component> {
    #[doc(hidden)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        NotForThisTarget(PhantomData)
    }
}

/// Whether something can be shown on this target. `ux!` asks it for an element with an `else`.
#[doc(hidden)]
pub trait Fits {
    const HERE: bool;
    fn shown(self) -> Node;
}

impl<V: IntoView> Fits for V {
    const HERE: bool = true;

    fn shown(self) -> Node {
        self.into_view()
    }
}

impl<Component> Fits for NotForThisTarget<Component> {
    const HERE: bool = false;

    fn shown(self) -> Node {
        Node::Fragment(Vec::new())
    }
}

#[doc(hidden)]
pub const fn fits<V: Fits, F: Fn() -> V + Copy>(_component: F) -> bool {
    V::HERE
}

#[doc(hidden)]
pub const fn fits_with<Props, V: Fits, F: Fn(Props) -> V + Copy>(_component: F) -> bool {
    V::HERE
}

/// `__on_target! { [ios web] { code } { other code } }`: the first code if this target is in the
/// list, and the second one if not. The macros write it, always with the targets in the order ios,
/// android, web, gtk, mac, windows. The crate of an app cannot ask by itself: it does not know
/// the names of the switches.
#[cfg(all(target_os = "ios", not(target_abi = "macabi")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([ios $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([$($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
}

#[cfg(target_os = "android")]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([$(ios)? android $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([$($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
}

/// A package of patchable components, which runs on both phones.
#[cfg(target_os = "wasi")]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([ios android $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([$($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
}

#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([web $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
    ([$one:ident $($more:ident)*] $here:tt $others:tt) => { $crate::__on_target! { [$($more)*] $here $others } };
}

/// The Mac has the system of an iPhone for the compiler, and is a target of its own for an app.
#[cfg(target_abi = "macabi")]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([mac $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
    ([$one:ident $($more:ident)*] $here:tt $others:tt) => { $crate::__on_target! { [$($more)*] $here $others } };
}

#[cfg(uxide_gtk)]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([gtk $($more:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
    ([$one:ident $($more:ident)*] $here:tt $others:tt) => { $crate::__on_target! { [$($more)*] $here $others } };
}

#[cfg(uxide_windows)]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([windows] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
    ([] { $($here:tt)* } { $($others:tt)* }) => { $($others)* };
    ([$one:ident $($more:ident)*] $here:tt $others:tt) => { $crate::__on_target! { [$($more)*] $here $others } };
}

/// Tests, where `Headless` stands for every target.
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_target {
    ([$($targets:ident)*] { $($here:tt)* } { $($others:tt)* }) => { $($here)* };
}

/// The first code in an app for Linux, and the second one everywhere else, tests too: they
/// have no GTK.
#[cfg(uxide_gtk)]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_gtk {
    ({ $($gtk:tt)* } { $($others:tt)* }) => { $($gtk)* };
}

#[cfg(not(uxide_gtk))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_gtk {
    ({ $($gtk:tt)* } { $($others:tt)* }) => { $($others)* };
}

/// The same for an app for Windows.
#[cfg(uxide_windows)]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_windows {
    ({ $($windows:tt)* } { $($others:tt)* }) => { $($windows)* };
}

#[cfg(not(uxide_windows))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_windows {
    ({ $($windows:tt)* } { $($others:tt)* }) => { $($others)* };
}
