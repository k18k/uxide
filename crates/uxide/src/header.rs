//! The title bar of a screen: a title that can change, and buttons in it.

use std::cell::Cell;
use std::rc::Rc;

use crate::context::{Context, provide_context, try_use_context};
use crate::platform::BuildScreen;
use crate::reactive::{Signal, effect, on_cleanup, signal};
use crate::view::Node;

/// What the title bar of one screen shows. For backends.
#[derive(Clone, Copy)]
pub struct Header {
    title: Signal<String>,
    actions: Signal<Vec<HeaderAction>>,
}

/// A button in a title bar.
#[derive(Clone)]
pub struct HeaderAction {
    id: u64,
    /// An icon's outline; the label is shown without one.
    pub icon: Option<&'static str>,
    /// What a screen reader says.
    pub label: String,
    /// At the start of the bar, beside the way back.
    pub leading: bool,
    /// Red: it takes something away.
    pub destructive: bool,
    pub on_click: Rc<dyn Fn()>,
}

/// A button that [`header_action`] has put into a title bar.
#[derive(Clone, Copy)]
pub struct HeaderButton(Option<(Header, u64)>);

impl HeaderButton {
    /// Puts it at the start of the bar: on the left, or on the right in a
    /// language like Arabic. On a pushed screen it stands beside the way back.
    pub fn leading(self) -> Self {
        self.change(|action| action.leading = true)
    }

    /// Shows it in red, for something that cannot be undone.
    pub fn destructive(self) -> Self {
        self.change(|action| action.destructive = true)
    }

    fn change(self, change: impl FnOnce(&mut HeaderAction)) -> Self {
        if let Some((header, id)) = self.0
            && header.actions.is_alive()
        {
            header.actions.update(|actions| {
                if let Some(action) = actions.iter_mut().find(|action| action.id == id) {
                    change(action);
                }
            });
        }
        self
    }
}

/// The header of the screen being built, in the context of everything in it.
/// A sheet has none, and must not reach the one of the screen under it.
#[derive(Clone, Copy)]
struct Current(Option<Header>);

thread_local! {
    /// On its way from the backend to the screen it builds.
    static NEXT: Cell<Option<Header>> = const { Cell::new(None) };
    static LAST_ID: Cell<u64> = const { Cell::new(0) };
}

impl Header {
    pub(crate) fn new(title: String) -> Header {
        Header { title: signal(title), actions: signal(Vec::new()) }
    }

    /// The title it has now.
    pub(crate) fn first_title(&self) -> String {
        self.title.get_untracked()
    }

    /// Builds a screen that knows its header. Call it in the scope of the screen.
    pub fn build(title: String, build: BuildScreen) -> (Header, Node) {
        let header = Header::new(title);
        NEXT.set(Some(header));
        (header, build())
    }

    /// The title. Reactive.
    pub fn title(&self) -> String {
        self.title.get()
    }

    /// The buttons, in the order in which they are read. Reactive.
    pub fn actions(&self) -> Vec<HeaderAction> {
        self.actions.get()
    }

    pub(crate) fn set_title(&self, title: String) {
        if self.title.is_alive() && self.title.get_untracked() != title {
            self.title.set(title);
        }
    }

    pub(crate) fn add(&self, icon: Option<&'static str>, label: String, on_click: impl Fn() + 'static) -> HeaderButton {
        if !self.actions.is_alive() {
            return HeaderButton(None);
        }
        let id = LAST_ID.get() + 1;
        LAST_ID.set(id);
        let action = HeaderAction {
            id,
            icon,
            label,
            leading: false,
            destructive: false,
            on_click: Rc::new(Context::bind(on_click)),
        };
        self.actions.update(|actions| actions.push(action));
        let actions = self.actions;
        // A button of an `if` goes with it.
        on_cleanup(move || {
            if actions.is_alive() {
                actions.update(|actions| actions.retain(|action| action.id != id));
            }
        });
        HeaderButton(Some((*self, id)))
    }

    /// Makes this the header of what is built from here on.
    pub(crate) fn provide(self) {
        provide_context(Current(Some(self)));
    }
}

/// Call at the start of a screen: gives it the header the backend made for it.
#[doc(hidden)]
pub fn begin_screen() {
    provide_context(Current(NEXT.take()));
}

fn current() -> Option<Header> {
    try_use_context::<Current>().and_then(|current| current.0)
}

/// Lets the title of this screen follow signals. Call it in the component
/// that is the screen, whether it was pushed or is the first of a `Stack`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Room(name: Signal<String>) -> impl IntoView {
///     set_title(move || name.get());
///     header_action(icons::SETTINGS, "Room settings", || sheet(|| ux! { Text { "Settings" } }));
///     ux! { Text { "No messages" } }
/// }
///
/// let app = uxide::headless::Headless::mount(|| {
///     let name = signal("Tea".to_string());
///     ux! { Stack { title: "Rooms", Button { on_click: move || push("", move || ux! { Room { name: name } }), "Open" } } }
/// });
/// assert_eq!(app.title().as_deref(), Some("Rooms"));
/// app.click("Open");
/// assert_eq!(app.title().as_deref(), Some("Tea"));
/// app.click("Room settings");
/// assert_eq!(app.texts(), ["Settings"]);
/// ```
pub fn set_title(title: impl Fn() -> String + 'static) {
    if let Some(header) = current() {
        effect(move || header.set_title(title()));
    }
}

/// Puts a button into the title bar of this screen, for as long as the
/// component that calls it is there. See [`set_title`] for where to call it.
///
/// `label` is what a screen reader says. With `None` for the icon it is what
/// the button shows: `header_action(None, "Done", save)`.
///
/// Buttons stand at the end of the bar, in the usual color:
/// `header_action(icons::TRASH, "Delete", ask).leading().destructive()` puts one
/// at the start, in red.
pub fn header_action(
    icon: impl Into<Option<&'static str>>,
    label: impl Into<String>,
    on_click: impl Fn() + 'static,
) -> HeaderButton {
    match current() {
        Some(header) => header.add(icon.into(), label.into(), on_click),
        None => HeaderButton(None),
    }
}
