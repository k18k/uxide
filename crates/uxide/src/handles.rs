//! Handles for what a screen does by itself but an app sometimes has to say:
//! where something scrolls to, and which text field has the focus.

use crate::context::Context;
use crate::reactive::{Signal, effect, signal, untrack};

/// Where to scroll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollTo {
    Start,
    End,
    /// So many points from the start.
    Offset(f64),
    /// The row of a `List` with this position.
    Row(usize),
}

/// Scrolls a `ScrollView` or a `List` from code. Made by [`scroll_handle`].
#[derive(Clone, Copy)]
pub struct Scroll {
    /// The number tells two equal wishes apart.
    wanted: Signal<(u64, Option<ScrollTo>)>,
}

/// A handle to give to one `ScrollView` or `List`:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Article() -> impl IntoView {
///     let scroll = scroll_handle();
///     ux! {
///         View {
///             ScrollView { scroll: scroll, Text { "A long text" } }
///             Button { on_click: move || scroll.to_start(), "To the top" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Article);
/// # app.click("To the top");
/// # assert_eq!(app.scrolled_to(), [uxide::ScrollTo::Start]);
/// ```
#[track_caller]
pub fn scroll_handle() -> Scroll {
    Scroll { wanted: signal((0, None)) }
}

impl Scroll {
    pub(crate) fn ask(&self, place: ScrollTo) {
        self.wanted.update(|(number, wanted)| {
            *number += 1;
            *wanted = Some(place);
        });
    }

    pub fn to_start(&self) {
        self.ask(ScrollTo::Start);
    }

    /// To the end of what is there once the current changes are on screen.
    pub fn to_end(&self) {
        self.ask(ScrollTo::End);
    }

    /// So many points from the start.
    pub fn to(&self, points: impl Into<f64>) {
        self.ask(ScrollTo::Offset(points.into()));
    }

    /// Shows a row of a `List`.
    pub fn to_row(&self, row: usize) {
        self.ask(ScrollTo::Row(row));
    }

    /// For backends: calls `scroll` for every wish, also one from before.
    pub fn bind(&self, scroll: impl Fn(ScrollTo) + 'static) {
        let wanted = self.wanted;
        effect(move || {
            if let (_, Some(place)) = wanted.get() {
                untrack(|| scroll(place));
            }
        });
    }
}

/// The focus of a text field. Made by [`focus_handle`].
#[derive(Clone, Copy)]
pub struct Focus {
    wanted: Signal<(u64, Option<bool>)>,
    has_it: Signal<bool>,
}

/// A handle to give to one `TextInput`:
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn SignIn() -> impl IntoView {
///     let (name, password) = (signal(String::new()), signal(String::new()));
///     let next = focus_handle();
///     ux! {
///         View {
///             TextInput { value: name, placeholder: "Name", return_key: ReturnKey::Next, on_submit: move || next.take() }
///             TextInput { value: password, placeholder: "Password", secure: true, focus: next }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(SignIn);
/// app.type_text("Name", "Ada");
/// app.submit("Name");
/// assert_eq!(app.focused().as_deref(), Some("Password"));
/// ```
#[track_caller]
pub fn focus_handle() -> Focus {
    Focus { wanted: signal((0, None)), has_it: signal(false) }
}

impl Focus {
    fn ask(&self, focus: bool) {
        self.wanted.update(|(number, wanted)| {
            *number += 1;
            *wanted = Some(focus);
        });
    }

    /// Puts the cursor into the field and opens the keyboard.
    pub fn take(&self) {
        self.ask(true);
    }

    /// Takes the cursor out of the field and closes the keyboard.
    pub fn release(&self) {
        self.ask(false);
    }

    /// Whether the cursor is in the field. Reactive.
    pub fn is_focused(&self) -> bool {
        self.has_it.get()
    }

    /// For backends: calls `change` for every wish, also one from before.
    pub fn bind(&self, change: impl Fn(bool) + 'static) {
        let wanted = self.wanted;
        effect(move || {
            if let (_, Some(focus)) = wanted.get() {
                untrack(|| change(focus));
            }
        });
    }

    /// For backends: tells that the field got or lost the focus.
    pub fn report(&self, has_it: bool) {
        // A field that goes away with its screen loses it too.
        if self.has_it.is_alive() && self.has_it.get_untracked() != has_it {
            self.has_it.set(has_it);
        }
    }
}

/// A handler with the context of the place it was written in.
pub(crate) fn bound(handler: impl Fn() + 'static) -> std::rc::Rc<dyn Fn()> {
    std::rc::Rc::new(Context::bind(handler))
}
