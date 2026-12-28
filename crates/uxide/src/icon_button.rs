//! A button that is only an icon, and the type for a handler that is handed on.

use std::rc::Rc;

use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::view::{
    Align, Appear, Color, Frame, Icon, IntoView, Justify, Node, Prop, View, frame_methods, frame_number,
};

/// A handler as a property of a component of yours. Any closure becomes one.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Remove(name: String, on_remove: Handler) -> impl IntoView {
///     ux! { Button { on_click: move || on_remove.run(), "Remove {name}" } }
/// }
///
/// #[component]
/// fn Page() -> impl IntoView {
///     let is_there = signal(true);
///     ux! {
///         View {
///             if is_there.get() {
///                 Remove { name: "it", on_remove: move || is_there.set(false) }
///             }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Page);
/// # assert!(app.click("Remove it"));
/// # assert!(app.buttons().is_empty());
/// ```
#[derive(Clone)]
pub struct Handler(Rc<dyn Fn()>);

impl Handler {
    pub fn run(&self) {
        (self.0)();
    }
}

impl<F: Fn() + 'static> From<F> for Handler {
    fn from(run: F) -> Self {
        Handler(Rc::new(run))
    }
}

/// A button that is only an icon, for a toolbar or a row. It needs a `label`: a
/// screen reader says it, and on a computer it shows when the pointer rests there.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Bar(notes: Signal<Vec<String>>) -> impl IntoView {
///     ux! {
///         Row {
///             IconButton { icon: icons::PLUS, label: "New note", on_click: move || notes.update(|all| all.push("".into())) }
///             IconButton { icon: icons::TRASH, label: "Delete all", disabled: move || notes.with(Vec::is_empty), on_click: move || notes.set(vec![]) }
///         }
///     }
/// }
/// # let notes = uxide::signal(vec![]);
/// # let app = uxide::headless::Headless::mount(move || ux! { Bar { notes } });
/// # assert!(app.click("New note"));
/// # assert_eq!(notes.get_untracked().len(), 1);
/// ```
pub struct IconButton {
    icon: Icon,
    size: f64,
    color: Option<Prop<Color>>,
    on_click: Option<Rc<dyn Fn()>>,
    disabled: Prop<bool>,
    frame: Frame,
}

impl Default for IconButton {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl IconButton {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        IconButton {
            icon: Icon::new(),
            size: 18.0,
            color: None,
            on_click: None,
            disabled: Prop::Static(false),
            frame: Frame::here(),
        }
    }

    /// The icon, such as `icons::PLUS`, or path data of an SVG for a grid of 24×24.
    pub fn icon(mut self, path: impl Into<String>) -> Self {
        self.icon = self.icon.path(path);
        self
    }

    /// The size of the icon in points; 18 unless set. The button is larger.
    pub fn size(mut self, points: impl Into<f64>) -> Self {
        self.size = points.into();
        self
    }

    /// The color of the icon; that of less important text unless set.
    pub fn color<M>(mut self, color: impl IntoProp<Color, M>) -> Self {
        self.color = Some(color.into_prop());
        self
    }

    #[doc(hidden)]
    pub fn color_with(self, color: impl Fn() -> Color + 'static) -> Self {
        self.color(Prop::Dynamic(Rc::new(color)))
    }

    /// Runs when the user taps or clicks.
    #[track_caller]
    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(crate::context::handler("on_click", handler)));
        self
    }

    /// Whether it is pale and does not react.
    pub fn disabled<M>(mut self, disabled: impl IntoProp<bool, M>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn disabled_with(self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled(Prop::Dynamic(Rc::new(disabled)))
    }

    frame_methods!();
}

impl IntoView for IconButton {
    fn into_view(self) -> Node {
        let IconButton { icon, size, color, on_click, disabled, frame } = self;
        let color = color.unwrap_or(Prop::Static(Color::SecondaryText));
        let mut button = View::new().align(Align::Center).justify(Justify::Center).padding(7).corner_radius(6);
        button = button.disabled(disabled).child(icon.size(size).color(color));
        button.on_click = on_click;
        button.frame = frame;
        button.into_view()
    }
}
