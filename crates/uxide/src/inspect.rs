//! A look at the app's signals while it runs: their values, how often they
//! changed and how much follows them. Only in debug builds.

use std::fmt::Debug;
use std::marker::PhantomData;

use crate::reactive::{Signal, name_signal, named_signals, signal};
use crate::view::{Color, IntoView, Node, ScrollView, Text, View};

pub use crate::reactive::SignalInfo;

/// Every signal that a component created with `let name = signal(...)` and
/// that is still alive. Empty in release builds.
pub fn signals() -> Vec<SignalInfo> {
    named_signals()
}

/// Opens a sheet with the app's signals, kept up to date. Does nothing in
/// release builds, so a button for it can stay in the code:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Settings() -> impl IntoView {
///     ux! {
///         View {
///             if cfg!(debug_assertions) { Button { on_click: open_inspector, "Inspector" } }
///         }
///     }
/// }
/// # uxide::headless::Headless::mount(Settings).click("Inspector");
/// ```
pub fn open_inspector() {
    if cfg!(debug_assertions) {
        crate::sheet(panel);
    }
}

fn panel() -> Node {
    let shown = signal(signals());
    crate::every(500, move || {
        let now = signals();
        if shown.with_untracked(|shown| *shown != now) {
            shown.set(now);
        }
    });
    let rows = Node::each(
        move || shown.get(),
        |info| {
            let times = if info.changes == 1 { "once" } else { "times" };
            let count = if info.changes == 1 { String::new() } else { format!("{} ", info.changes) };
            let readers = if info.readers == 1 { "reader" } else { "readers" };
            let mut value = info.value;
            if value.chars().count() > 200 {
                value = value.chars().take(200).chain("…".chars()).collect();
            }
            let row = View::new().gap(2).child(Text::new().text(format!("{} = {value}", info.name)).bold(true)).child(
                Text::new()
                    .text(format!(
                        "{}, {} · changed {count}{times} · {} {readers}",
                        info.component, info.place, info.readers
                    ))
                    .font_size(13)
                    .color(Color::SecondaryText),
            );
            vec![row.into_view()]
        },
    );
    ScrollView::new()
        .padding(20)
        .gap(14)
        .child(Text::new().text("Signals").font_size(20).bold(true))
        .child(rows)
        .into_view()
}

/// Finds out whether a type can be written with `{:?}`. The two traits have
/// the same method; the compiler takes the first one that fits.
#[doc(hidden)]
pub struct Probe<T>(PhantomData<T>);

#[doc(hidden)]
pub fn probe<T>(_: Signal<T>) -> Probe<T> {
    Probe(PhantomData)
}

#[doc(hidden)]
pub trait Writable<T> {
    fn show(&self) -> Option<fn(&T) -> String>;
}

impl<T: Debug> Writable<T> for Probe<T> {
    fn show(&self) -> Option<fn(&T) -> String> {
        Some(|value| format!("{value:?}"))
    }
}

#[doc(hidden)]
pub trait NotWritable<T> {
    fn show(&self) -> Option<fn(&T) -> String>;
}

impl<T> NotWritable<T> for &Probe<T> {
    fn show(&self) -> Option<fn(&T) -> String> {
        None
    }
}

#[doc(hidden)]
pub fn name<T: 'static>(
    signal: Signal<T>,
    name: &'static str,
    component: &'static str,
    show: Option<fn(&T) -> String>,
) {
    name_signal(signal, name, component, show);
}
