//! A look at the app while it runs: its elements, its signals, and what has
//! changed why. Only in debug builds.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Debug;
use std::marker::PhantomData;
use std::panic::Location;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::platform::{Request, env, platform};
use crate::reactive::{Keep, Signal, name_signal, named_signals, on_cleanup, signal, signals_by_element, untrack};
use crate::view::{Color, IntoView, Node, Prop, Row, ScrollView, Text, View};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

pub use crate::reactive::SignalInfo;

/// Every signal that a component created with `let name = signal(...)` and
/// that is still alive. Empty in release builds.
pub fn signals() -> Vec<SignalInfo> {
    named_signals()
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// An element that is shown now; see [`elements`].
#[derive(Debug, Clone, PartialEq)]
pub struct ElementInfo {
    pub id: u64,
    /// The element around it.
    pub parent: Option<u64>,
    /// `Text`, `Button`…
    pub name: &'static str,
    /// What it says, or its label.
    pub text: Option<String>,
    /// The component that creates it.
    pub component: Option<&'static str>,
    /// The file and line that create it.
    pub place: String,
    /// The signals that it follows, by their names, or else their places.
    pub signals: Vec<String>,
}

struct Element {
    parent: Option<u64>,
    name: &'static str,
    text: Option<Prop<String>>,
    component: Option<&'static str>,
    place: &'static Location<'static>,
}

thread_local! {
    static ELEMENTS: RefCell<BTreeMap<u64, Element>> = const { RefCell::new(BTreeMap::new()) };
    /// The element that is being built, or whose effect is running.
    static CURRENT: Cell<Option<u64>> = const { Cell::new(None) };
    static CAUSE: Cell<Option<Cause>> = const { Cell::new(None) };
    static CHANGES: RefCell<VecDeque<Logged>> = const { RefCell::new(VecDeque::new()) };
}

/// Every element that is shown now, in the order in which they were created.
/// Empty in release builds.
pub fn elements() -> Vec<ElementInfo> {
    let mut signals = signals_by_element();
    let mut texts = Vec::new();
    let mut found: Vec<ElementInfo> = ELEMENTS.with_borrow(|elements| {
        let info = |(id, element): (&u64, &Element)| {
            texts.push(element.text.clone());
            ElementInfo {
                id: *id,
                parent: element.parent,
                name: element.name,
                text: None,
                component: element.component,
                place: written(element.place),
                signals: signals.remove(id).unwrap_or_default(),
            }
        };
        elements.iter().map(info).collect()
    });
    // A text is code of the app, so nothing is borrowed while it runs.
    for (info, text) in found.iter_mut().zip(texts) {
        info.text = text.map(|text| untrack(|| text.current())).filter(|text| !text.is_empty());
    }
    found
}

fn written(place: &Location) -> String {
    format!("{}:{}", place.file(), place.line())
}

/// Whether this is code of the framework, whose elements and signals do not
/// interest an app.
fn is_ours(place: &Location) -> bool {
    let own = file!().trim_end_matches("inspect.rs");
    // The tests of the framework are apps too.
    place.file().starts_with(own) && !place.file().ends_with("lib.rs")
}

/// Puts back what was current before.
#[must_use]
pub(crate) struct Inside(Option<u64>);

impl Drop for Inside {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

/// For backends: `node` is being built until the result is dropped.
pub(crate) fn enter(node: &Node) -> Inside {
    let outer = Inside(CURRENT.get());
    if !cfg!(debug_assertions) {
        return outer;
    }
    if let Some(frame) = node.frame()
        && let (Some((place, component)), Some(id)) = (frame.origin, frame.element_ref)
        && !is_ours(place)
    {
        let id = id.id();
        let element = Element {
            parent: CURRENT.get(),
            name: node.name(),
            text: match node {
                Node::Text(text) => Some(text.content.clone()),
                Node::Button(button) => Some(button.label.clone()),
                _ => frame.label.clone(),
            },
            component,
            place,
        };
        ELEMENTS.with_borrow_mut(|elements| elements.insert(id, element));
        CURRENT.set(Some(id));
        on_cleanup(move || {
            let _ = ELEMENTS.try_with(|elements| elements.borrow_mut().remove(&id));
        });
    }
    outer
}

pub(crate) fn current_element() -> Option<u64> {
    CURRENT.get()
}

/// The effect of an element runs until the result is dropped.
pub(crate) fn inside(element: Option<u64>) -> Inside {
    Inside(CURRENT.replace(element))
}

// ---------------------------------------------------------------------------
// Changes
// ---------------------------------------------------------------------------

/// What makes signals change.
type Cause = (&'static str, &'static Location<'static>);

struct Logged {
    cause: Option<Cause>,
    signal: String,
    readers: Vec<String>,
    times: usize,
}

/// A signal that has changed; see [`changes`].
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The handler that ran, like `on_click, src/form.rs:40`. `None` for what
    /// the user types, timers and answers of a server.
    pub cause: Option<String>,
    /// The name of the signal, or else its place.
    pub signal: String,
    /// The elements that were updated, like `Button, src/form.rs:42`.
    pub elements: Vec<String>,
    /// How often the same happened in a row.
    pub times: usize,
}

/// The last hundred changes of signals, oldest first. Empty in release builds.
pub fn changes() -> Vec<Change> {
    CHANGES.with_borrow(|changes| {
        let info = |logged: &Logged| Change {
            cause: logged.cause.map(|(name, place)| format!("{name}, {}", written(place))),
            signal: logged.signal.clone(),
            elements: logged.readers.clone(),
            times: logged.times,
        };
        changes.iter().map(info).collect()
    })
}

/// Puts back the cause before.
#[must_use]
pub(crate) struct Because(Option<Cause>);

impl Drop for Because {
    fn drop(&mut self) {
        CAUSE.set(self.0);
    }
}

/// A handler of an element runs until the result is dropped.
pub(crate) fn because(name: &'static str, place: &'static Location<'static>) -> Because {
    Because(CAUSE.replace(cfg!(debug_assertions).then_some((name, place))))
}

/// The cause of what happens now, for a task that goes on later.
pub(crate) fn cause() -> Option<Cause> {
    CAUSE.get()
}

pub(crate) fn because_of(cause: Option<Cause>) -> Because {
    Because(CAUSE.replace(cause))
}

/// What to call a signal; `None` for one of the framework.
pub(crate) fn signal_name(name: Option<&str>, place: &Location) -> Option<String> {
    name.map(str::to_string).or_else(|| (!is_ours(place)).then(|| written(place)))
}

/// Remembers that a signal has changed.
pub(crate) fn changed(name: Option<&str>, place: &Location, readers: Vec<u64>) {
    const KEPT: usize = 100;
    let Some(signal) = signal_name(name, place) else {
        return;
    };
    let readers = ELEMENTS.with_borrow(|elements| {
        let found = readers.iter().filter_map(|id| elements.get(id));
        found.map(|element| format!("{}, {}", element.name, written(element.place))).collect::<Vec<_>>()
    });
    CHANGES.with_borrow_mut(|changes| {
        let cause = CAUSE.get();
        if let Some(last) = changes.back_mut()
            && (last.cause, &last.signal, &last.readers) == (cause, &signal, &readers)
        {
            last.times += 1;
            return;
        }
        if changes.len() == KEPT {
            changes.pop_front();
        }
        changes.push_back(Logged { cause, signal, readers, times: 1 });
    });
}

// ---------------------------------------------------------------------------
// Pointing at an element
// ---------------------------------------------------------------------------

#[native_module(ios = "UxideInspecting", android = "dev.uxide.Inspecting", web = "UxideInspecting", gtk = gtk, windows = windows, mac)]
trait Inspecting {
    /// Waits for a touch and answers with the numbers of the elements there,
    /// the smallest first. Nothing under the finger gets the touch.
    fn pick() -> Vec<u64>;
    /// Marks an element for a moment.
    fn mark(id: u64);
}

/// The element that was touched and those around it, innermost first.
fn chain(touched: &[u64]) -> Vec<ElementInfo> {
    let mut all: BTreeMap<u64, ElementInfo> = elements().into_iter().map(|info| (info.id, info)).collect();
    let mut next = touched.iter().copied().find(|id| all.contains_key(id));
    let mut found = Vec::new();
    while let Some(info) = next.and_then(|id| all.remove(&id)) {
        next = info.parent;
        found.push(info);
    }
    found
}

// ---------------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------------

/// Opens a sheet with the app's signals and elements, kept up to date. Does
/// nothing in release builds, so a button for it can stay in the code:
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
///
/// `uxide run --inspect` shows the same, with the whole tree of elements, in a
/// browser on your computer.
pub fn open_inspector() {
    if cfg!(debug_assertions) {
        crate::sheet(|| panel(Vec::new()));
    }
}

fn note(text: String) -> Text {
    Text::new().text(text).font_size(13).color(Color::SecondaryText)
}

fn short(value: &str) -> String {
    if value.chars().count() > 200 { value.chars().take(200).chain("…".chars()).collect() } else { value.to_string() }
}

fn signal_row(info: &SignalInfo) -> Node {
    let times = if info.changes == 1 { "once" } else { "times" };
    let count = if info.changes == 1 { String::new() } else { format!("{} ", info.changes) };
    let readers = if info.readers == 1 { "reader" } else { "readers" };
    let about = format!("{}, {} · changed {count}{times} · {} {readers}", info.component, info.place, info.readers);
    let title = format!("{} = {}", info.name, short(&info.value));
    View::new().gap(2).child(Text::new().text(title).bold(true)).child(note(about)).into_view()
}

fn element_row(info: &ElementInfo) -> Node {
    let component = info.component.map(|name| format!("{name}, ")).unwrap_or_default();
    let follows =
        if info.signals.is_empty() { String::new() } else { format!(" · follows {}", info.signals.join(", ")) };
    let title =
        format!("{}{}", info.name, info.text.as_ref().map(|text| format!(" \"{}\"", short(text))).unwrap_or_default());
    let about = format!("{component}{}{follows}", info.place);
    View::new().gap(2).child(Text::new().text(title).bold(true)).child(note(about)).into_view()
}

fn change_row(change: &Change) -> Node {
    let times = if change.times > 1 { format!(" ({} times)", change.times) } else { String::new() };
    let cause = change.cause.as_deref().unwrap_or("outside of a handler");
    let readers = if change.elements.is_empty() { "nothing".to_string() } else { change.elements.join("; ") };
    let title = format!("{}{times}", change.signal);
    let about = format!("{cause} → {readers}");
    View::new().gap(2).child(Text::new().text(title).bold(true)).child(note(about)).into_view()
}

/// `touched`: what the user has pointed at, innermost first.
fn panel(touched: Vec<ElementInfo>) -> Node {
    let now = || (signals(), changes());
    let shown = signal(now());
    crate::every(500, move || {
        let now = now();
        if shown.with_untracked(|shown| *shown != now) {
            shown.set(now);
        }
    });
    let title = |text: &str| Text::new().text(text).font_size(20).bold(true);
    let point = || {
        crate::dismiss();
        // Once the sheet is gone.
        let pick = || Inspecting::pick().then(|ids| crate::sheet(move || panel(chain(&ids))));
        platform().timeout(400, Box::new(pick));
    };
    let head = Row::new()
        .justify(crate::Justify::SpaceBetween)
        .child(title("Inspector"))
        .child(crate::Button::new().text("Point at an element").on_click(point));
    let mut all = ScrollView::new().padding(20).gap(14).child(head);
    if !touched.is_empty() {
        all = touched.iter().fold(all, |all, info| all.child(element_row(info)));
    }
    all.child(title("Signals"))
        .child(Node::each(move || shown.get().0, |info| vec![signal_row(&info)]))
        .child(title("Changes"))
        .child(Node::each(
            move || shown.get().1.into_iter().rev().collect::<Vec<_>>(),
            |change| vec![change_row(&change)],
        ))
        .into_view()
}

// ---------------------------------------------------------------------------
// On the computer
// ---------------------------------------------------------------------------

/// Everything, for the page that `uxide run --inspect` shows.
fn report(picked: &[u64]) -> Value {
    let signals = signals().into_iter().map(|info| {
        json!({
            "name": info.name, "component": info.component, "value": short(&info.value), "place": info.place,
            "changes": info.changes, "readers": info.readers,
        })
    });
    let elements = elements().into_iter().map(|info| {
        json!({
            "id": info.id, "parent": info.parent, "name": info.name, "component": info.component,
            "text": info.text.as_deref().map(short),
            "place": info.place, "signals": info.signals,
        })
    });
    let changes = changes().into_iter().map(|change| {
        json!({ "cause": change.cause, "signal": change.signal, "elements": change.elements, "times": change.times })
    });
    json!({
        "signals": signals.collect::<Vec<_>>(), "elements": elements.collect::<Vec<_>>(),
        "changes": changes.collect::<Vec<_>>(), "picked": picked,
    })
}

/// Tells `uxide run --inspect` about the app twice a second, and does what its
/// page asks for.
pub(crate) fn connect() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(address) = env("UXIDE_INSPECT") else {
        return;
    };
    let picked = std::rc::Rc::new(RefCell::new(Vec::new()));
    let is_waiting = std::rc::Rc::new(Cell::new(false));
    crate::every(500, move || {
        if is_waiting.replace(true) {
            return;
        }
        let (picked, is_waiting) = (picked.clone(), is_waiting.clone());
        let body = report(&picked.borrow());
        // As a text, so that a browser sends it without asking first.
        let request = Request { body: serde_json::to_vec(&body).ok(), ..Request::post(address.clone()) };
        let answered = move |answer: Result<crate::Response, String>| {
            is_waiting.set(false);
            let order: Value = answer.ok().and_then(|answer| answer.json().ok()).unwrap_or_default();
            if let Some(id) = order["mark"].as_u64() {
                Inspecting::mark(id).run();
            }
            if order["pick"] == true {
                platform().hide_keyboard();
                Inspecting::pick().then(move |ids| {
                    *picked.borrow_mut() = chain(&ids).iter().map(|info| info.id).collect();
                });
            }
        };
        platform().http(request, Box::new(answered));
    });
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

/// The same for a type that a hot reload can write as JSON and read again.
#[doc(hidden)]
pub trait Keepable<T> {
    fn keep(&self) -> Option<Keep<T>>;
}

// Not for every lifetime: the compiler would choose this for `&'static str` too, and then refuse it.
impl<T: Serialize + Deserialize<'static>> Keepable<T> for Probe<T> {
    fn keep(&self) -> Option<Keep<T>> {
        let read = |written: Value| {
            // A few bytes for each reload while somebody develops, so that a text may point into it.
            serde_json::from_str(Box::leak(written.to_string().into_boxed_str())).ok()
        };
        Some((|value| serde_json::to_value(value).ok(), read))
    }
}

#[doc(hidden)]
pub trait NotKeepable<T> {
    fn keep(&self) -> Option<Keep<T>>;
}

impl<T> NotKeepable<T> for &Probe<T> {
    fn keep(&self) -> Option<Keep<T>> {
        None
    }
}

#[doc(hidden)]
pub fn name<T: 'static>(
    signal: Signal<T>,
    name: &'static str,
    component: &'static str,
    show: Option<fn(&T) -> String>,
    keep: Option<Keep<T>>,
) {
    name_signal(signal, name, component, show, keep);
}
