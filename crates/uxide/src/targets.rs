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
//!
//! # The platforms of the app
//!
//! `#[uxide::main(ios, android, web)]` says what the app is for, and the compiler compares the modules and the
//! components in it with that list, whichever platform it compiles for. Nothing happens in a browser here:
//!
//! ```compile_fail,E0277
//! use uxide::contacts::Contacts;
//!
//! #[uxide::main(android, web)]
//! # fn start() {}
//! fn invite() {
//!     Contacts::pick_phone().then(|_picked| {});
//! }
//! ```
//!
//! This is complete, and so would the one above be in an app for `android` alone:
//!
//! ```
//! # use uxide::contacts::Contacts;
//! #[uxide::main(android, web)]
//! # fn start() {}
//! fn invite() {
//!     Contacts::pick_phone().or(|| None).then(|_picked| {});
//! }
//! ```
//!
//! ```
//! # use uxide::contacts::Contacts;
//! #[uxide::main(android)]
//! # fn start() {}
//! fn invite() {
//!     Contacts::pick_phone().then(|_picked| {});
//! }
//! ```
//!
//! A component for some targets needs an `else` in the same way:
//!
//! ```compile_fail,E0277
//! use uxide::prelude::*;
//!
//! #[uxide::main(android, web)]
//! # fn start() {}
//! #[component(android)]
//! fn Shake() -> impl IntoView {
//!     ux! { Text { "Shake to undo" } }
//! }
//!
//! #[component]
//! fn Help() -> impl IntoView {
//!     ux! { View { Shake {} } }
//! }
//! ```
//!
//! Inside of it only its own targets count:
//!
//! ```
//! use uxide::contacts::Contacts;
//! use uxide::prelude::*;
//!
//! #[uxide::main(android, web)]
//! # fn start() {}
//! #[component(android)]
//! fn Invite() -> impl IntoView {
//!     ux! { Button { on_click: async move || { Contacts::pick_phone().await; }, "Invite a friend" } }
//! }
//!
//! #[component]
//! fn Help() -> impl IntoView {
//!     ux! { View { Invite {} else {} } }
//! }
//! ```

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

/// Stands for the app that this is compiled for. `#[uxide::main(ios, android)]` gives it a list, `List`, with the
/// platforms that the app is *not* for. There is one such list in an app, so the compiler finds it wherever
/// something has to work on all of its platforms, also while it compiles for only one of them.
#[doc(hidden)]
pub enum TheApp {}

/// The tests of Uxide itself are an app for phones.
#[cfg(test)]
mod tests {
    use super::{IsFor, TheApp, without_gtk, without_mac, without_web, without_windows};

    pub enum Phones {}
    impl IsFor<Phones> for TheApp {}
    impl without_web for Phones {}
    impl without_gtk for Phones {}
    impl without_mac for Phones {}
    impl without_windows for Phones {}
}

#[diagnostic::on_unimplemented(
    message = "this does not work on every platform, and only an app says which ones it is for",
    label = "needs a fallback here",
    note = "a library is for any app: add `.or(|| value)`, `.otherwise(|| action())`, or `.or_nothing()` for events, or return the call to the app",
    note = "an app has its platforms in `#[uxide::main(ios, android, web)]`"
)]
#[doc(hidden)]
pub trait IsFor<List> {}

/// A list of platforms does not have this one: a trait for each, so that each has its name in the message.
macro_rules! left_out {
    ($($name:ident $text:literal)*) => { $(
        #[diagnostic::on_unimplemented(
            message = $text,
            label = "needs a fallback here",
            note = "say what happens there: `.or(|| value)` or `.otherwise(|| action())` before this, `.or_nothing()` for events, or `else {{ … }}` behind a component",
            note = "if the app is not meant for it, take it out of `#[uxide::main(…)]`, and inside of a component for some targets out of its `#[component(…)]`"
        )]
        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        pub trait $name {}
    )* };
}

left_out! {
    without_ios "this does not work on `ios`, and the app is for it"
    without_android "this does not work on `android`, and the app is for it"
    without_web "this does not work on `web`, and the app is for it"
    without_gtk "this does not work on `gtk`, and the app is for it"
    without_mac "this does not work on `mac`, and the app is for it"
    without_windows "this does not work on `windows`, and the app is for it"
}

/// A module or a component that works on every platform of the list. The macros write it.
#[doc(hidden)]
pub trait Covers<List> {}

/// The same for the list of the app.
#[doc(hidden)]
pub trait WorksHere<List> {}

/// Inside of a component for some targets, its macro writes this before whatever starts a call, so that only the targets
/// of the component count. Here for everything else that has a method with such a name.
#[doc(hidden)]
pub trait Within: Sized {
    fn __within<List>(self, _here: List) -> Self {
        self
    }
}

impl<T> Within for T {}

/// What a component for some targets returns, where it is there. Not a view by itself: `ux!` asks first
/// whether it fits.
pub struct ForTargets<Component, V>(V, PhantomData<Component>);

impl<Component, V> ForTargets<Component, V> {
    #[doc(hidden)]
    pub fn new(view: V) -> Self {
        ForTargets(view, PhantomData)
    }
}

impl<Component, V: IntoView> Fits for ForTargets<Component, V> {
    const HERE: bool = true;

    fn shown(self) -> Node {
        self.0.into_view()
    }
}

/// What `ux!` can show without an `else`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be shown on the target this is compiled for",
    label = "not a view here",
    note = "a component that is for other targets needs something in its place: `Name {{ … }} else {{ … }}`, or `else {{}}` for nothing",
    note = "or the component that uses it is for these targets only: `#[component(ios, android)]`"
)]
#[doc(hidden)]
pub trait Shows<List> {
    type Plain: IntoView;
    fn plain(self) -> Self::Plain;
}

impl<V: IntoView> Shows<()> for V {
    type Plain = V;

    fn plain(self) -> V {
        self
    }
}

impl<List, Component: WorksHere<List>, V: IntoView> Shows<List> for ForTargets<Component, V> {
    type Plain = V;

    fn plain(self) -> V {
        self.0
    }
}

#[doc(hidden)]
pub fn everywhere<List, S: Shows<List>>(shown: S) -> S::Plain {
    shown.plain()
}

/// The same inside of a component for some targets.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be shown on the target this is compiled for",
    label = "not a view here",
    note = "a component that is for other targets needs something in its place: `Name {{ … }} else {{ … }}`, or `else {{}}` for nothing"
)]
#[doc(hidden)]
pub trait ShowsWithin<List> {
    type Plain: IntoView;
    fn plain(self) -> Self::Plain;
}

impl<List, V: IntoView> ShowsWithin<List> for V {
    type Plain = V;

    fn plain(self) -> V {
        self
    }
}

impl<List, Component: Covers<List>, V: IntoView> ShowsWithin<List> for ForTargets<Component, V> {
    type Plain = V;

    fn plain(self) -> V {
        self.0
    }
}

#[doc(hidden)]
pub fn within<List, S: ShowsWithin<List>>(_here: List, shown: S) -> S::Plain {
    shown.plain()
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
