//! The elements a screen is made of. A component runs once and returns a
//! tree of [`Node`]s; a platform backend turns each node into one native view
//! and binds its reactive parts to signals. The tree is never rebuilt or
//! diffed.
//!
//! Elements are normally written with the `ux!` macro, which calls the
//! builder methods defined here: `name: value` becomes `.name(value)`, and
//! `name: move || value` (a closure) becomes `.name_with(closure)`, which
//! keeps that one property in sync with the signals the closure reads.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::panic::Location;
use std::rc::Rc;

use crate::canvas::{Point, Shape, Size};
use crate::context::{Context, Position, Restore};
use crate::gradient::Fill;
use crate::handles::{Focus, Scroll, ScrollTo, bound};
use crate::header::Header;
use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::reactive::{Scope, Signal, effect, memo, signal, untrack};
use crate::returns::{NewTab, begin_stack, begin_tab};

/// One element of the UI tree.
pub enum Node {
    View(View),
    Row(Row),
    ScrollView(ScrollView),
    Layers(Layers),
    Text(Text),
    Button(Button),
    TextInput(TextInput),
    Image(Image),
    Switch(Switch),
    Spinner(Spinner),
    Icon(Icon),
    Canvas(Canvas),
    List(List),
    Tabs(Tabs),
    Tab(Tab),
    Stack(Stack),
    Native(Native),
    /// Several nodes in a row, such as a component's `children`.
    Fragment(Vec<Node>),
    /// Children that come and go: an `if`, `match` or `for` in `ux!`.
    Dynamic(Dynamic),
    /// The rows of a `for` with a `key`.
    Keyed(Keyed),
}

/// Tells the backend how to build an element of this kind; see `late.rs`.
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    all(target_arch = "wasm32", not(target_os = "wasi")),
    uxide_gtk,
    uxide_windows
))]
fn learn<E: crate::late::Late>() {
    E::learn();
}

/// Tests know every element, and a package builds none by itself.
#[cfg(not(any(
    target_os = "ios",
    target_os = "android",
    all(target_arch = "wasm32", not(target_os = "wasi")),
    uxide_gtk,
    uxide_windows
)))]
fn learn<E>() {}

impl Node {
    /// The element's name, for error messages and debugging.
    pub fn name(&self) -> &'static str {
        match self {
            Node::View(_) => "View",
            Node::Row(_) => "Row",
            Node::ScrollView(_) => "ScrollView",
            Node::Layers(_) => "Layers",
            Node::Keyed(_) => "Keyed",
            Node::Text(_) => "Text",
            Node::Button(_) => "Button",
            Node::TextInput(_) => "TextInput",
            Node::Image(_) => "Image",
            Node::Switch(_) => "Switch",
            Node::Spinner(_) => "Spinner",
            Node::Icon(_) => "Icon",
            Node::Canvas(_) => "Canvas",
            Node::List(_) => "List",
            Node::Tabs(_) => "Tabs",
            Node::Tab(_) => "Tab",
            Node::Stack(_) => "Stack",
            Node::Native(_) => "Native",
            Node::Fragment(_) => "Fragment",
            Node::Dynamic(_) => "Dynamic",
        }
    }

    /// The size and opacity settings every visible element has.
    pub fn frame(&self) -> Option<&Frame> {
        Some(match self {
            Node::View(element) => &element.frame,
            Node::Row(element) => &element.frame,
            Node::ScrollView(element) => &element.frame,
            Node::Layers(element) => &element.frame,
            Node::Text(element) => &element.frame,
            Node::Button(element) => &element.frame,
            Node::TextInput(element) => &element.frame,
            Node::Image(element) => &element.frame,
            Node::Switch(element) => &element.frame,
            Node::Spinner(element) => &element.frame,
            Node::Icon(element) => &element.frame,
            Node::Canvas(element) => &element.frame,
            Node::List(element) => &element.frame,
            Node::Native(element) => &element.frame,
            Node::Tabs(_) | Node::Tab(_) | Node::Stack(_) | Node::Fragment(_) | Node::Dynamic(_) | Node::Keyed(_) => {
                return None;
            }
        })
    }

    /// Shows `then()` while `condition()` is true and `otherwise()` while it
    /// is false. The children are replaced only when the condition flips,
    /// not every time a signal it reads changes.
    pub fn when(
        condition: impl Fn() -> bool + 'static,
        then: impl Fn() -> Vec<Node> + 'static,
        otherwise: impl Fn() -> Vec<Node> + 'static,
    ) -> Node {
        Node::switch(condition, move |now| if now { then() } else { otherwise() })
    }

    /// Shows `build(value)` for the current `value()`, and builds again only
    /// when the value becomes different. Backs `match` and `if let`.
    pub fn switch<K: PartialEq + Clone + 'static>(
        value: impl Fn() -> K + 'static,
        build: impl Fn(K) -> Vec<Node> + 'static,
    ) -> Node {
        let shown = RefCell::new(None);
        let context = Context::here();
        Node::Dynamic(Dynamic(Rc::new(move || {
            let now = value();
            if shown.borrow().as_ref() == Some(&now) {
                return None;
            }
            *shown.borrow_mut() = Some(now.clone());
            Some(Scope::run(|| context.run(|| untrack(|| build(now)))))
        })))
    }

    /// Shows `row(item)` for every item of `items()`. All rows are created
    /// again whenever a signal read by `items` changes; for long lists use
    /// [`List`], which reuses rows.
    pub fn each<I: IntoIterator>(
        items: impl Fn() -> I + 'static,
        row: impl Fn(I::Item) -> Vec<Node> + 'static,
    ) -> Node {
        let context = Context::here();
        Node::Dynamic(Dynamic(Rc::new(move || {
            let items = items();
            Some(Scope::run(|| context.run(|| untrack(|| items.into_iter().flat_map(&row).collect()))))
        })))
    }

    /// Like [`Node::each`], but keeps the rows of items that did not change.
    /// Rows are told apart by `key`; an item that is different under the same
    /// key gets a new row.
    pub fn each_keyed<I: IntoIterator, K: Eq + Hash + 'static>(
        items: impl Fn() -> I + 'static,
        key: impl Fn(&I::Item) -> K + 'static,
        row: impl Fn(I::Item) -> Vec<Node> + 'static,
    ) -> Node
    where
        I::Item: Clone + PartialEq + 'static,
    {
        let context = Context::here();
        let row: Rc<dyn Fn(I::Item) -> Vec<Node>> = Rc::new(row);
        let known: KnownRows<K, I::Item> = RefCell::default();
        let last_id = Cell::new(0);
        learn::<Keyed>();
        Node::Keyed(Keyed(Rc::new(move || {
            let items = items();
            let mut before = known.take();
            let mut now = HashMap::new();
            let mut rows = Vec::new();
            for (at, item) in items.into_iter().enumerate() {
                // Two items with one key are the first and the second of it.
                let mut place = (key(&item), 0);
                while now.contains_key(&place) {
                    place.1 += 1;
                }
                let kept = before.remove(&place).filter(|(old, ..)| *old == item);
                let (id, position, node) = match kept {
                    Some((_, id, position)) => (id, position, None),
                    None => {
                        last_id.set(last_id.get() + 1);
                        let (context, position) = context.row();
                        (last_id.get(), position, Some(Node::once(context, row.clone(), item.clone())))
                    }
                };
                if let Some(position) = &position {
                    position.set(at as u64);
                }
                now.insert(place, (item, id, position));
                rows.push(KeyedRow { id, node });
            }
            known.replace(now);
            rows
        })))
    }

    /// A place that is built once, when the backend gets to it.
    fn once<T: Clone + 'static>(context: Context, row: Rc<dyn Fn(T) -> Vec<Node>>, item: T) -> Node {
        let built = Cell::new(false);
        Node::Dynamic(Dynamic(Rc::new(move || {
            if built.replace(true) {
                return None;
            }
            Some(Scope::run(|| context.run(|| untrack(|| row(item.clone())))))
        })))
    }
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Anything that can be placed in the UI tree.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be shown on the target this is compiled for",
    label = "not a view here",
    note = "a component that is for other targets needs something in its place: `Name {{ … }} else {{ … }}`, or `else {{}}` for nothing",
    note = "or the component that uses it is for these targets only: `#[component(ios, android)]`"
)]
pub trait IntoView {
    fn into_view(self) -> Node;
}

impl IntoView for Node {
    fn into_view(self) -> Node {
        self
    }
}

impl IntoView for Vec<Node> {
    fn into_view(self) -> Node {
        Node::Fragment(self)
    }
}

impl IntoView for String {
    fn into_view(self) -> Node {
        Text::new().text(self).into_view()
    }
}

impl IntoView for &str {
    fn into_view(self) -> Node {
        Text::new().text(self).into_view()
    }
}

/// What a component receives when elements are nested inside it. Declare a
/// `children: Children` parameter and place them with `{children}`.
pub type Children = Vec<Node>;

/// Adds `child` to `children`, unpacking fragments.
pub(crate) fn push_child(children: &mut Vec<Node>, child: Node) {
    match child {
        Node::Fragment(nodes) => nodes.into_iter().for_each(|node| push_child(children, node)),
        node => children.push(node),
    }
}

/// A place in the tree whose children change over time. A backend calls
/// [`Dynamic::render`] inside an effect and swaps the children it manages
/// whenever that returns new ones. Only this place changes; the rest of the
/// tree is untouched.
#[derive(Clone)]
pub struct Dynamic(Rc<dyn Fn() -> Option<(Vec<Node>, Scope)>>);

impl Dynamic {
    /// The children to show now, or `None` to keep the current ones. Reads
    /// the signals the condition or the list depends on.
    ///
    /// The [`Scope`] owns the state of the components among the children. The
    /// backend drops it when it has removed them.
    pub fn render(&self) -> Option<(Vec<Node>, Scope)> {
        let (nodes, scope) = (self.0)()?;
        let mut children = Vec::with_capacity(nodes.len());
        nodes.into_iter().for_each(|node| push_child(&mut children, node));
        Some((children, scope))
    }
}

/// The item and the row for each key, and for each repetition of a key.
type KnownRows<K, T> = RefCell<HashMap<(K, usize), (T, u64, Option<Position>)>>;

/// The rows of a `for` with a `key`: rows whose item did not change stay as
/// they are, with their focus, their state and their scroll position.
#[derive(Clone)]
pub struct Keyed(Rc<dyn Fn() -> Vec<KeyedRow>>);

/// A row that should be shown.
pub struct KeyedRow {
    id: u64,
    /// What to build, unless the row is there already.
    node: Option<Node>,
}

/// The rows a backend shows, in order.
pub struct KeyedRows<V>(Vec<(u64, V, Scope)>);

impl<V> Default for KeyedRows<V> {
    fn default() -> Self {
        KeyedRows(Vec::new())
    }
}

impl Keyed {
    /// Brings `shown` up to date. Reads the signals the list depends on, so
    /// call it in an effect. `remove` takes a view away and `place` puts one,
    /// new or already shown, at a position.
    pub fn update<V>(
        &self,
        shown: &mut KeyedRows<V>,
        build: impl Fn(&Node) -> V,
        remove: impl Fn(&V),
        place: impl Fn(&V, usize),
    ) {
        let rows = (self.0)();
        let gone: Vec<_> = shown.0.extract_if(.., |(id, ..)| !rows.iter().any(|row| row.id == *id)).collect();
        for (_, view, scope) in gone {
            remove(&view);
            drop(scope);
        }
        for (index, row) in rows.into_iter().enumerate() {
            let entry = match row.node {
                Some(node) => {
                    let (view, scope) = Scope::run(|| build(&node));
                    (row.id, view, scope)
                }
                None => match shown.0.iter().position(|(id, ..)| *id == row.id) {
                    Some(now) if now == index => continue,
                    Some(now) => shown.0.remove(now),
                    None => continue,
                },
            };
            place(&entry.1, index);
            shown.0.insert(index, entry);
        }
    }
}

impl<V> KeyedRows<V> {
    /// The rows in their order.
    pub fn iter(&self) -> impl Iterator<Item = &V> {
        self.0.iter().map(|(_, view, _)| view)
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What an `if` in `ux!` can ask: a `bool`, or a `Signal<bool>`.
#[diagnostic::on_unimplemented(
    message = "an `if` needs a `bool` or a `Signal<bool>`, not `{Self}`",
    label = "not a condition",
    note = "to show something for an `Option` or a `Result`, write `if let Some(value) = signal.get() {{ ... }}`"
)]
pub trait Condition {
    fn holds(self) -> bool;
}

impl Condition for bool {
    fn holds(self) -> bool {
        self
    }
}

impl Condition for Signal<bool> {
    fn holds(self) -> bool {
        self.get()
    }
}

/// A component that needs no properties, so `Name {}` is enough.
#[diagnostic::on_unimplemented(
    message = "this component has properties that are not set",
    label = "set them here: `Name {{ property: value }}`"
)]
pub trait NoProps<V> {
    fn build(self) -> V;
}

impl<V, F: FnOnce() -> V> NoProps<V> for F {
    fn build(self) -> V {
        self()
    }
}

/// A property that is either fixed or computed from signals.
#[derive(Clone)]
pub enum Prop<T> {
    Static(T),
    /// Re-evaluated whenever a signal it reads changes.
    Dynamic(Rc<dyn Fn() -> T>),
}

impl<T: Clone> Prop<T> {
    /// The value right now. Inside an effect, reading a dynamic property
    /// subscribes the effect to the signals it uses.
    pub fn current(&self) -> T {
        match self {
            Prop::Static(value) => value.clone(),
            Prop::Dynamic(compute) => compute(),
        }
    }

    /// Whether it can change.
    pub fn is_dynamic(&self) -> bool {
        matches!(self, Prop::Dynamic(_))
    }
}

impl<T: Clone + 'static> Prop<T> {
    /// Keeps `apply` in sync with the property: called once for a fixed
    /// value, and again on every change of the signals a dynamic one reads.
    /// This is how a backend ties one native property to its signals.
    pub fn bind(&self, apply: impl Fn(T) + 'static) {
        match self {
            Prop::Static(value) => apply(value.clone()),
            Prop::Dynamic(compute) => {
                let compute = compute.clone();
                effect(move || apply(compute()));
            }
        }
    }
}

impl<T: Default> Default for Prop<T> {
    fn default() -> Self {
        Prop::Static(T::default())
    }
}

/// Text that is either fixed or computed from signals.
pub type TextSource = Prop<String>;

/// A color. The named ones follow the system's light and dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Color {
    /// The main text color.
    Text,
    /// Less prominent text.
    SecondaryText,
    /// The screen's background.
    Background,
    /// The background of cards and grouped content.
    Surface,
    /// The app's highlight color, used by buttons and links.
    Accent,
    /// Text and icons placed on the accent color.
    OnAccent,
    /// Things that need attention but are not errors.
    Warning,
    /// Errors and destructive actions.
    Danger,
    /// Confirmations.
    Success,
    /// Thin lines between items.
    Separator,
    /// A color of your own, defined in the [`crate::Theme`] by name.
    Custom(&'static str),
    /// A fixed color that does not change with the appearance.
    Rgb(u8, u8, u8),
    /// Nothing: what is behind shows.
    Clear,
    /// Any of the others, see-through; made by [`Color::alpha`].
    Translucent(Translucent),
}

/// A see-through color. Made by [`Color::alpha`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Translucent {
    base: Base,
    alpha: u8,
}

/// What a [`Translucent`] is made of. A `Color` cannot hold another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Base {
    /// The position in `ROLES`.
    Role(u8),
    Custom(&'static str),
    Rgb(u8, u8, u8),
}

const ROLES: [Color; 10] = [
    Color::Text,
    Color::SecondaryText,
    Color::Background,
    Color::Surface,
    Color::Accent,
    Color::OnAccent,
    Color::Warning,
    Color::Danger,
    Color::Success,
    Color::Separator,
];

impl Color {
    pub const WHITE: Color = Color::Rgb(255, 255, 255);
    pub const BLACK: Color = Color::Rgb(0, 0, 0);

    /// A fixed color from a hex number, like `Color::hex(0xFF8800)`.
    pub const fn hex(rgb: u32) -> Color {
        Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    /// A fixed, see-through color. `alpha` goes from 0 to 1.
    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: f64) -> Color {
        Color::Rgb(red, green, blue).alpha(alpha)
    }

    /// This color, see-through: `Color::Accent.alpha(0.15)`. 0 cannot be seen
    /// and 1 is the color itself. It follows the theme and dark mode as before.
    pub const fn alpha(self, alpha: f64) -> Color {
        let (color, before) = self.parts();
        let alpha = (alpha.clamp(0.0, 1.0) * before * 255.0 + 0.5) as u8;
        let base = match color {
            Color::Text => Base::Role(0),
            Color::SecondaryText => Base::Role(1),
            Color::Background => Base::Role(2),
            Color::Surface => Base::Role(3),
            Color::Accent => Base::Role(4),
            Color::OnAccent => Base::Role(5),
            Color::Warning => Base::Role(6),
            Color::Danger => Base::Role(7),
            Color::Success => Base::Role(8),
            Color::Separator => Base::Role(9),
            Color::Custom(name) => Base::Custom(name),
            Color::Rgb(red, green, blue) => Base::Rgb(red, green, blue),
            // `parts` returns neither.
            Color::Clear | Color::Translucent(_) => return Color::Clear,
        };
        match alpha {
            0 => Color::Clear,
            255 => color,
            alpha => Color::Translucent(Translucent { base, alpha }),
        }
    }

    /// For backends: a color that is not see-through, and how much of it
    /// there is, from 0 to 1.
    pub const fn parts(self) -> (Color, f64) {
        match self {
            Color::Clear => (Color::BLACK, 0.0),
            Color::Translucent(Translucent { base, alpha }) => {
                let color = match base {
                    Base::Role(index) => ROLES[index as usize],
                    Base::Custom(name) => Color::Custom(name),
                    Base::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
                };
                (color, alpha as f64 / 255.0)
            }
            color => (color, 1.0),
        }
    }
}

/// Where children sit across a container's direction, or how a text is aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    Start,
    Center,
    End,
    /// Fill the available space (the default for containers).
    #[default]
    Stretch,
}

/// Where children sit along a container's direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    /// First and last child at the edges, equal space between the rest.
    SpaceBetween,
}

/// How heavy text is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Weight {
    #[default]
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    /// The weight as the 100-900 number CSS and font files use.
    pub fn number(self) -> u16 {
        match self {
            Weight::Regular => 400,
            Weight::Medium => 500,
            Weight::Semibold => 600,
            Weight::Bold => 700,
        }
    }
}

/// Size and opacity, available on every visible element.
#[derive(Clone, Default)]
pub struct Frame {
    /// The share of the parent's leftover space this element takes along the
    /// parent's direction; 0 keeps its natural size.
    pub grow: f64,
    pub width: Option<Prop<f64>>,
    pub height: Option<Prop<f64>>,
    pub min_width: Option<Prop<f64>>,
    pub max_width: Option<Prop<f64>>,
    /// The name under which native modules find it.
    pub element_ref: Option<ElementRef>,
    /// 0 is invisible, 1 is solid.
    pub opacity: Option<Prop<f64>>,
    /// Moves the element from its place without moving its neighbours.
    pub offset_x: Option<Prop<f64>>,
    pub offset_y: Option<Prop<f64>>,
    /// 1 is the natural size.
    pub scale: Option<Prop<f64>>,
    /// In degrees, clockwise.
    pub rotate: Option<Prop<f64>>,
    /// In degrees, around the line from top to bottom.
    pub flip: Option<Prop<f64>>,
    /// Milliseconds for one turn, again and again. 0 stands still.
    pub spin: Option<Prop<f64>>,
    /// Milliseconds from full to low opacity and back, again and again.
    pub pulse: Option<Prop<f64>>,
    /// How long a change of the look takes, in milliseconds.
    pub animate: Option<f64>,
    pub appear: Option<Appear>,
    pub disappear: Option<Appear>,
    /// What a screen reader says.
    pub label: Option<Prop<String>>,
    /// Whether a screen reader says that it is the chosen one.
    pub selected: Option<Prop<bool>>,
    /// The element that a menu opens on, for the menus module.
    pub(crate) menu: Option<Rc<Cell<ElementRef>>>,
    /// Where the code of the app creates it, and in which component. Only in
    /// debug builds.
    pub origin: Option<(&'static Location<'static>, Option<&'static str>)>,
}

impl Frame {
    /// The frame of an element that is created here. In debug builds the
    /// inspector finds each one, by the number that native modules use too.
    #[track_caller]
    pub(crate) fn here() -> Frame {
        if !cfg!(debug_assertions) {
            return Frame::default();
        }
        let component = crate::context::try_use_context::<crate::context::Component>().map(|component| component.0);
        Frame {
            origin: Some((Location::caller(), component)),
            element_ref: Some(crate::element_ref()),
            ..Frame::default()
        }
    }
}

/// The space inside a container. The more exact setting wins, in whatever
/// order they are written: a side over `x` and `y`, and those over `all`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Padding {
    pub all: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub start: Option<f64>,
    pub end: Option<f64>,
}

/// The space on each side, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    pub top: f64,
    pub bottom: f64,
    pub start: f64,
    pub end: f64,
}

impl Padding {
    /// The space on each side, with the sides that were set on their own.
    pub fn edges(&self) -> Edges {
        let (x, y) = (self.x.unwrap_or(self.all), self.y.unwrap_or(self.all));
        Edges {
            top: self.top.unwrap_or(y),
            bottom: self.bottom.unwrap_or(y),
            start: self.start.unwrap_or(x),
            end: self.end.unwrap_or(x),
        }
    }
}

/// How an element comes on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appear {
    /// Becomes visible bit by bit.
    Fade,
    /// Fades in while it moves up a little.
    Rise,
    /// Fades in while it grows to its size.
    Grow,
}

/// A number of the [`Frame`] that can be fixed or reactive.
macro_rules! frame_number {
    ($(#[$doc:meta])* $name:ident, $with:ident) => {
        $(#[$doc])*
        pub fn $name<M>(mut self, value: impl IntoProp<f64, M>) -> Self {
            self.frame.$name = Some(value.into_prop());
            self
        }

        #[doc(hidden)]
        pub fn $with<N: Into<f64>>(mut self, value: impl Fn() -> N + 'static) -> Self {
            self.frame.$name = Some(Prop::Dynamic(Rc::new(move || value().into())));
            self
        }
    };
}

/// Adds the [`Frame`] builder methods to an element.
macro_rules! frame_methods {
    () => {
        /// Lets native modules act on this element; see [`element_ref`](crate::element_ref).
        pub fn element_ref(mut self, element: ElementRef) -> Self {
            self.frame.element_ref = Some(element);
            if let Some(menu) = &self.frame.menu {
                menu.set(element);
            }
            self
        }

        /// A menu of the system that opens on a tap: `[MenuItem::new("Rename", …)]`. For
        /// a `Button`, or a container with an `Icon` in it. With a closure it can
        /// follow signals.
        pub fn menu<M>(mut self, items: impl $crate::menus::IntoMenu<M>) -> Self {
            $crate::menus::attach(&mut self.frame, true, items.into_menu());
            self
        }

        #[doc(hidden)]
        pub fn menu_with<M>(self, items: impl $crate::menus::IntoMenu<M>) -> Self {
            self.menu(items)
        }

        /// A menu that opens on a long press, or with the right button of a mouse. What
        /// is in it should be possible in another way too: nobody sees that it is there.
        pub fn context_menu<M>(mut self, items: impl $crate::menus::IntoMenu<M>) -> Self {
            $crate::menus::attach(&mut self.frame, false, items.into_menu());
            self
        }

        #[doc(hidden)]
        pub fn context_menu_with<M>(self, items: impl $crate::menus::IntoMenu<M>) -> Self {
            self.context_menu(items)
        }

        /// Takes a share of the parent's leftover space along its direction.
        /// Siblings split the space in proportion to their values.
        pub fn grow(mut self, share: impl Into<f64>) -> Self {
            self.frame.grow = share.into();
            self
        }

        frame_number!(
            /// As wide as this, in points, instead of as its content or the space around it
            /// asks for.
            width,
            width_with
        );

        frame_number!(
            /// The element is as wide as its content, but never wider than this:
            /// a text in it goes on in another line.
            max_width,
            max_width_with
        );

        frame_number!(
            /// At least as wide as this, in points.
            min_width,
            min_width_with
        );

        frame_number!(
            /// As high as this, in points.
            height,
            height_with
        );

        /// 0 is invisible, 1 is solid.
        pub fn opacity<M>(mut self, opacity: impl IntoProp<f64, M>) -> Self {
            self.frame.opacity = Some(opacity.into_prop());
            self
        }

        /// Like [`opacity`](Self::opacity), from a closure. `ux!` calls this.
        #[doc(hidden)]
        pub fn opacity_with<N: Into<f64>>(mut self, opacity: impl Fn() -> N + 'static) -> Self {
            self.frame.opacity = Some(Prop::Dynamic(Rc::new(move || opacity().into())));
            self
        }

        frame_number!(
            /// Moves the element sideways, in points; its neighbours stay.
            offset_x,
            offset_x_with
        );
        frame_number!(
            /// Moves the element down, in points; its neighbours stay.
            offset_y,
            offset_y_with
        );
        frame_number!(
            /// Draws the element larger or smaller; 1 is its natural size.
            scale,
            scale_with
        );
        frame_number!(
            /// Turns the element clockwise, in degrees.
            rotate,
            rotate_with
        );
        frame_number!(
            /// Turns the element around the line from its top to its bottom, in
            /// degrees, like a card: at 90 only its edge is seen, at 180 its
            /// content is the wrong way round. Change the content at 90, and go
            /// back to 0 to show another side.
            flip,
            flip_with
        );
        frame_number!(
            /// Turns the element round and round: the milliseconds of one turn,
            /// or 0 to stand still. The platform does it, without any code of
            /// yours running, and not for people who want less motion.
            spin,
            spin_with
        );
        frame_number!(
            /// Lets the element fade and come back again and again, like the red
            /// dot of a recording: the milliseconds for both, or 0 for not at all.
            pulse,
            pulse_with
        );

        /// Lets changes of the opacity, offset, scale, rotation and
        /// background take this many milliseconds instead of jumping.
        pub fn animate(mut self, milliseconds: impl Into<f64>) -> Self {
            self.frame.animate = Some(milliseconds.into());
            self
        }

        /// What a screen reader says for the element. A tappable container
        /// says the texts inside it unless this is set; a text field and a
        /// button that is only an icon need it.
        pub fn label<M>(mut self, label: impl IntoProp<String, M>) -> Self {
            self.frame.label = Some(label.into_prop());
            self
        }

        /// Like [`label`](Self::label), from a closure. `ux!` calls this.
        #[doc(hidden)]
        pub fn label_with<S: Into<String>>(mut self, label: impl Fn() -> S + 'static) -> Self {
            self.frame.label = Some(Prop::Dynamic(Rc::new(move || label().into())));
            self
        }

        /// Tells a screen reader that this is the chosen one of several, such
        /// as a filter. It does not change how the element looks.
        pub fn selected<M>(mut self, selected: impl IntoProp<bool, M>) -> Self {
            self.frame.selected = Some(selected.into_prop());
            self
        }

        /// Like [`selected`](Self::selected), from a closure. `ux!` calls this.
        #[doc(hidden)]
        pub fn selected_with(mut self, selected: impl Fn() -> bool + 'static) -> Self {
            self.frame.selected = Some(Prop::Dynamic(Rc::new(selected)));
            self
        }

        /// Says how the element goes when an `if`, a `match` or a `for` takes
        /// it away. `animate` says how long it takes, 250 milliseconds
        /// without it.
        pub fn disappear(mut self, disappear: Appear) -> Self {
            self.frame.disappear = Some(disappear);
            self
        }

        /// Says how the element comes on screen.
        pub fn appear(mut self, appear: Appear) -> Self {
            self.frame.appear = Some(appear);
            self
        }
    };
}
pub(crate) use {frame_methods, frame_number};

/// How far something was dragged from where it was.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Drag {
    /// Points to the right.
    pub x: f64,
    /// Points down.
    pub y: f64,
    /// Whether the finger has let go. This is the last call of a drag.
    pub done: bool,
}

/// How far two fingers have moved apart or together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pinch {
    /// 1 at the start, 2 when the fingers are twice as far apart.
    pub scale: f64,
    /// Whether a finger has let go. This is the last call of a pinch.
    pub done: bool,
}

/// Pulling something that scrolls down at its top to load it again.
#[derive(Default, Clone)]
pub struct Refresh {
    pub handler: Option<Rc<dyn Fn()>>,
    /// Whether it still loads. Without it the wheel turns for a moment.
    pub running: Option<Prop<bool>>,
}

/// How long the wheel turns when nobody says when it is over, in milliseconds.
pub const REFRESH_TIME: u32 = 800;

impl Refresh {
    /// Starts loading, and keeps `stop` informed about its end. For
    /// backends: call it once per element, in the scope that builds it. The
    /// returned function runs when the user has pulled.
    pub fn connect(&self, stop: impl Fn() + 'static) -> Option<impl Fn() + 'static> {
        let handler = self.handler.clone()?;
        let (running, stop) = (self.running.clone(), Rc::new(stop));
        if let Some(running) = &running {
            let stop = stop.clone();
            running.bind(move |running| {
                if !running {
                    stop();
                }
            });
        }
        Some(move || {
            handler();
            let (running, stop) = (running.clone(), stop.clone());
            crate::after(REFRESH_TIME, move || {
                // It may have been over before anybody saw it.
                if running.is_none_or(|running| !untrack(|| running.current())) {
                    stop();
                }
            });
        })
    }
}

/// What code says about the position of something that scrolls.
#[derive(Default, Clone, Copy)]
pub struct Scrolling {
    pub handle: Option<Scroll>,
    pub stick_to_end: bool,
}

/// Adds pulling down to refresh to an element that scrolls.
macro_rules! refresh_methods {
    () => {
        /// Scrolls it from code; see [`scroll_handle`](crate::scroll_handle).
        pub fn scroll(mut self, handle: Scroll) -> Self {
            self.scrolling.handle = Some(handle);
            self
        }

        /// Starts at the end and stays there when content is added or the
        /// keyboard opens, as in a chat. Who has scrolled up stays there.
        pub fn stick_to_end(mut self, stick: bool) -> Self {
            self.scrolling.stick_to_end = stick;
            self
        }

        /// Runs when the user pulls the content down at its top. Say with
        /// `refreshing` how long it takes. A mouse cannot pull, so offer a
        /// button on a computer.
        #[track_caller]
        pub fn on_refresh(mut self, handler: impl Fn() + 'static) -> Self {
            self.refresh.handler = Some(Rc::new(crate::context::handler("on_refresh", handler)));
            self
        }

        /// Whether the turning circle shows, usually while a query is `fetching`.
        pub fn refreshing<M>(mut self, running: impl IntoProp<bool, M>) -> Self {
            self.refresh.running = Some(running.into_prop());
            self
        }

        /// Whether it still loads, such as `move || todos.fetching()`.
        #[doc(hidden)]
        pub fn refreshing_with(mut self, running: impl Fn() -> bool + 'static) -> Self {
            self.refresh.running = Some(Prop::Dynamic(Rc::new(running)));
            self
        }
    };
}

/// Defines a container element.
macro_rules! container {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Default)]
        pub struct $name {
            /// Space between the edges and the children, in points.
            pub padding: Padding,
            /// Space between neighbouring children, in points.
            pub gap: f64,
            pub background: Option<Prop<Fill>>,
            pub corner_radius: f64,
            /// The width of the line around the container, in points.
            pub border: f64,
            /// Lines on single sides, which win over `border`.
            pub borders: Padding,
            /// Win over `corner_radius`.
            pub corner_radius_top: Option<f64>,
            pub corner_radius_bottom: Option<f64>,
            /// How high the container seems to be above what is behind it.
            pub shadow: f64,
            /// Whether children that do not fit go on in another line; only
            /// a [`Row`] can do that.
            pub wrap: bool,
            /// How long children glide to a new place, in milliseconds.
            pub animate_layout: Option<f64>,
            pub border_color: Option<Prop<Color>>,
            /// Where children sit across the container's direction.
            pub align: Align,
            /// Where children sit along the container's direction.
            pub justify: Justify,
            pub on_click: Option<Rc<dyn Fn()>>,
            pub on_long_press: Option<Rc<dyn Fn()>>,
            pub on_drag: Option<Rc<dyn Fn(Drag)>>,
            pub on_pinch: Option<Rc<dyn Fn(Pinch)>>,
            pub disabled: Option<Prop<bool>>,
            /// Only a [`ScrollView`] can be pulled.
            pub refresh: Refresh,
            pub scrolling: Scrolling,
            pub children: Vec<Node>,
            pub frame: Frame,
        }

        impl $name {
            /// An empty one. `ux!` calls this.
            #[track_caller]
            pub fn new() -> Self {
                Self { frame: Frame::here(), ..Self::default() }
            }

            /// Free space inside the edges, in points, on every side.
            pub fn padding(mut self, points: impl Into<f64>) -> Self {
                self.padding.all = points.into();
                self
            }

            /// The space at the start and the end; wins over `padding`.
            pub fn padding_x(mut self, points: impl Into<f64>) -> Self {
                self.padding.x = Some(points.into());
                self
            }

            /// The space above and below; wins over `padding`.
            pub fn padding_y(mut self, points: impl Into<f64>) -> Self {
                self.padding.y = Some(points.into());
                self
            }

            /// Like [`padding`](Self::padding), above the content.
            pub fn padding_top(mut self, points: impl Into<f64>) -> Self {
                self.padding.top = Some(points.into());
                self
            }

            /// Like [`padding`](Self::padding), below the content.
            pub fn padding_bottom(mut self, points: impl Into<f64>) -> Self {
                self.padding.bottom = Some(points.into());
                self
            }

            /// The space on the side where a line of text starts.
            pub fn padding_start(mut self, points: impl Into<f64>) -> Self {
                self.padding.start = Some(points.into());
                self
            }

            /// Like [`padding`](Self::padding), where a line of text ends: on the right in
            /// English.
            pub fn padding_end(mut self, points: impl Into<f64>) -> Self {
                self.padding.end = Some(points.into());
                self
            }

            /// The space between the children, in points.
            pub fn gap(mut self, points: impl Into<f64>) -> Self {
                self.gap = points.into();
                self
            }

            /// A color, or a [`Gradient`](crate::Gradient).
            pub fn background<M>(mut self, fill: impl IntoProp<Fill, M>) -> Self {
                self.background = Some(fill.into_prop());
                self
            }

            /// Like [`background`](Self::background), from a closure. `ux!` calls this.
            #[doc(hidden)]
            pub fn background_with<F: Into<Fill>>(mut self, fill: impl Fn() -> F + 'static) -> Self {
                self.background = Some(Prop::Dynamic(Rc::new(move || fill().into())));
                self
            }

            /// How round the corners are, in points. What is inside is cut off there.
            pub fn corner_radius(mut self, points: impl Into<f64>) -> Self {
                self.corner_radius = points.into();
                self
            }

            /// Rounds only the upper corners. Where both differ, iOS uses the
            /// larger radius for both.
            pub fn corner_radius_top(mut self, points: impl Into<f64>) -> Self {
                self.corner_radius_top = Some(points.into());
                self
            }

            /// Rounds the two corners at the bottom.
            pub fn corner_radius_bottom(mut self, points: impl Into<f64>) -> Self {
                self.corner_radius_bottom = Some(points.into());
                self
            }

            /// Lets the container float above what is behind it, with a
            /// shadow for this height in points. It needs a `background`.
            pub fn shadow(mut self, height: impl Into<f64>) -> Self {
                self.shadow = height.into();
                self
            }

            /// The line on each side, for backends.
            pub fn border_edges(&self) -> Edges {
                Padding { all: self.border, ..self.borders }.edges()
            }

            /// The radius of the upper and of the lower corners, for backends.
            pub fn corners(&self) -> (f64, f64) {
                let or = |own: Option<f64>| own.unwrap_or(self.corner_radius);
                (or(self.corner_radius_top), or(self.corner_radius_bottom))
            }

            /// Where the children are across the direction of the container: `Start`,
            /// `Center`, `End` or `Stretch`.
            pub fn align(mut self, align: Align) -> Self {
                self.align = align;
                self
            }

            /// What happens to free space along the direction of the container.
            pub fn justify(mut self, justify: Justify) -> Self {
                self.justify = justify;
                self
            }

            /// Draws a line around the container, in the separator color
            /// unless `border_color` says otherwise.
            pub fn border(mut self, points: impl Into<f64>) -> Self {
                self.border = points.into();
                self
            }

            /// Draws a line on one side only.
            pub fn border_top(mut self, points: impl Into<f64>) -> Self {
                self.borders.top = Some(points.into());
                self
            }

            /// A line below, as wide as this in points.
            pub fn border_bottom(mut self, points: impl Into<f64>) -> Self {
                self.borders.bottom = Some(points.into());
                self
            }

            /// A line where text begins: on the left in English.
            pub fn border_start(mut self, points: impl Into<f64>) -> Self {
                self.borders.start = Some(points.into());
                self
            }

            /// A line where text ends: on the right in English.
            pub fn border_end(mut self, points: impl Into<f64>) -> Self {
                self.borders.end = Some(points.into());
                self
            }

            /// The color of the lines set with `border`; that of separators if it is not
            /// given.
            pub fn border_color<M>(mut self, color: impl IntoProp<Color, M>) -> Self {
                self.border_color = Some(color.into_prop());
                self
            }

            /// Like [`border_color`](Self::border_color), from a closure. `ux!` calls this.
            #[doc(hidden)]
            pub fn border_color_with(mut self, color: impl Fn() -> Color + 'static) -> Self {
                self.border_color = Some(Prop::Dynamic(Rc::new(color)));
                self
            }

            frame_methods!();

            /// Makes the whole container tappable. It dims while pressed.
            #[track_caller]
            pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
                self.on_click = Some(Rc::new(crate::context::handler("on_click", handler)));
                self
            }

            /// Whether `on_click` and the other gestures do nothing for now.
            /// The container is dimmed like a [`Button`], and screen readers
            /// say it. Controls inside it have a `disabled` of their own.
            pub fn disabled<M>(mut self, disabled: impl IntoProp<bool, M>) -> Self {
                self.disabled = Some(disabled.into_prop());
                self
            }

            /// Like [`disabled`](Self::disabled), from a closure. `ux!` calls this.
            #[doc(hidden)]
            pub fn disabled_with(self, disabled: impl Fn() -> bool + 'static) -> Self {
                self.disabled(disabled)
            }

            /// Lets the children glide to their new places, in this many
            /// milliseconds, when an `if` or a `for` among them changes.
            pub fn animate_layout(mut self, milliseconds: impl Into<f64>) -> Self {
                self.animate_layout = Some(milliseconds.into());
                self
            }

            /// Runs when a finger rests on the container for half a second,
            /// or for a click with the right mouse button. Offer what it does
            /// in another way too: not everybody finds or manages it.
            #[track_caller]
            pub fn on_long_press(mut self, handler: impl Fn() + 'static) -> Self {
                self.on_long_press = Some(Rc::new(crate::context::handler("on_long_press", handler)));
                self
            }

            /// Runs while a finger or the mouse drags the container. In
            /// something that scrolls only sideways movements are a drag.
            #[track_caller]
            pub fn on_drag(mut self, handler: impl Fn(Drag) + 'static) -> Self {
                self.on_drag = Some(Rc::new(crate::context::handler_with("on_drag", handler)));
                self
            }

            /// Runs while two fingers move apart or together on the container.
            /// In a browser also for the same gesture on a trackpad, and for
            /// the wheel of a mouse with Ctrl. It ends a drag.
            #[track_caller]
            pub fn on_pinch(mut self, handler: impl Fn(Pinch) + 'static) -> Self {
                self.on_pinch = Some(Rc::new(crate::context::handler_with("on_pinch", handler)));
                self
            }

            /// Adds a child after the others. In `ux!`, write it inside the braces.
            pub fn child(mut self, child: impl IntoView) -> Self {
                push_child(&mut self.children, child.into_view());
                self
            }

            /// Adds a text child.
            pub fn text<M>(self, content: impl IntoProp<String, M>) -> Self {
                self.child(Text::new().text(content))
            }

            /// Adds a text child computed from signals.
            #[doc(hidden)]
            pub fn text_with<S: Into<String>>(self, compute: impl Fn() -> S + 'static) -> Self {
                self.child(Text::new().text_with(compute))
            }
        }

        impl IntoView for $name {
            fn into_view(mut self) -> Node {
                if let Some(disabled) = self.disabled.clone() {
                    let works = move || !untrack(|| disabled.current());
                    if let Some(run) = self.on_click.take() {
                        let works = works.clone();
                        self.on_click = Some(Rc::new(move || if works() { run() }));
                    }
                    if let Some(run) = self.on_long_press.take() {
                        let works = works.clone();
                        self.on_long_press = Some(Rc::new(move || if works() { run() }));
                    }
                    if let Some(run) = self.on_pinch.take() {
                        let works = works.clone();
                        self.on_pinch = Some(Rc::new(move |pinch| if works() { run(pinch) }));
                    }
                    if let Some(run) = self.on_drag.take() {
                        self.on_drag = Some(Rc::new(move |drag| if works() { run(drag) }));
                    }
                }
                if let Some(disabled) = self.disabled.clone() {
                    let own = self.frame.opacity.take();
                    let dimmed = move || {
                        let own = own.as_ref().map_or(1.0, Prop::current);
                        if disabled.current() { own * DISABLED_OPACITY } else { own }
                    };
                    self.frame.opacity = Some(Prop::Dynamic(Rc::new(dimmed)));
                }
                Node::$name(self)
            }
        }
    };
}

/// How see-through something disabled is.
const DISABLED_OPACITY: f64 = 0.4;

container!(
    /// A container that stacks its children in a column.
    View
);
container!(
    /// A container that lays its children out side by side. Each child is
    /// as wide as its content; give a child `grow: 1` to stretch it.
    Row
);
impl Row {
    /// Puts children that do not fit into another line, such as chips. They
    /// keep their own size: `grow` and `Align::Stretch` mean nothing then.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

container!(
    /// Like [`View`], but scrolls vertically when its children do not fit.
    /// It takes all the height its parent has left.
    ScrollView
);

impl ScrollView {
    refresh_methods!();
}

container!(
    /// Puts its children on top of each other, the first at the bottom. All
    /// are as large as the largest. To place a layer in a corner, make it a
    /// `View` with `align` and `justify`; its empty parts let taps through.
    Layers
);

/// A run of text.
#[derive(Default)]
pub struct Text {
    pub content: TextSource,
    /// In points; the platform's default size when `None`.
    pub font_size: Option<f64>,
    pub weight: Weight,
    /// The distance between lines, in points.
    pub line_height: Option<f64>,
    /// A font family for this text alone; the theme's font otherwise.
    pub font: Option<String>,
    pub color: Option<Prop<Color>>,
    /// `Start` unless set; `Stretch` means the same as `Start`.
    pub align: Align,
    /// The most lines to show; 0 means no limit.
    pub max_lines: u32,
    /// How many times larger than `font_size` the text may get with the
    /// size that people set in the system.
    pub max_scale: Option<f64>,
    /// Whether people can select a part of it and copy that.
    pub selectable: bool,
    /// Parts with looks of their own, in place of `content`, which then has their texts together.
    pub spans: Option<Prop<Vec<Span>>>,
    pub frame: Frame,
}

/// A part of a text with a look of its own, for [`Text::spans`]. With an [`on_click`](Self::on_click)
/// it is a link.
#[derive(Clone, Default)]
pub struct Span {
    pub text: String,
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub weight: Option<Weight>,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub font: Option<String>,
    /// In points, before the text size the user chose.
    pub font_size: Option<f64>,
    /// What a tap on this part does.
    pub on_click: Option<Rc<dyn Fn()>>,
    /// Where it leads, if that is an address: a browser shows it and can open it in another tab.
    pub address: Option<String>,
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Span { text, color, background, weight, italic, underline, strike, font, font_size, on_click, address } =
            self;
        f.debug_struct("Span")
            .field("text", text)
            .field("color", color)
            .field("background", background)
            .field("weight", weight)
            .field("italic", italic)
            .field("underline", underline)
            .field("strike", strike)
            .field("font", font)
            .field("font_size", font_size)
            .field("on_click", &on_click.is_some())
            .field("address", address)
            .finish()
    }
}

/// Two parts are equal when they look the same and run the same closure: one that is made anew can have
/// other values in it.
impl PartialEq for Span {
    fn eq(&self, other: &Self) -> bool {
        let same_click = match (&self.on_click, &other.on_click) {
            (None, None) => true,
            (Some(one), Some(other)) => Rc::ptr_eq(one, other),
            _ => false,
        };
        same_click
            && self.text == other.text
            && self.color == other.color
            && self.background == other.background
            && self.weight == other.weight
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strike == other.strike
            && self.font == other.font
            && self.font_size == other.font_size
            && self.address == other.address
    }
}

impl Span {
    /// A part that looks like the text around it, until it is told otherwise.
    pub fn new(text: impl Into<String>) -> Self {
        Span { text: text.into(), ..Self::default() }
    }

    /// A link to an address, in the color of links: a tap opens it as
    /// [`open_url`](crate::open_url) does.
    pub fn link(text: impl Into<String>, address: impl Into<String>) -> Self {
        let address = address.into();
        let opened = address.clone();
        Span {
            address: Some(address),
            ..Span::new(text).color(Color::Accent).on_click(move || crate::open_url(&opened))
        }
    }

    /// Makes this part a link that runs `on_click`. It looks as you say, so give it a color or a line
    /// below it. A tap beside it still belongs to what is around the text.
    pub fn on_click(mut self, on_click: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// The color behind the letters, to mark something that was found.
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Shorthand for `weight(Weight::Bold)`.
    pub fn bold(self) -> Self {
        self.weight(Weight::Bold)
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = Some(weight);
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    /// A line through the letters, for something that is done or gone.
    pub fn strike(mut self) -> Self {
        self.strike = true;
        self
    }

    /// The name of a font, such as `"monospace"`.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.font = Some(family.into());
        self
    }

    pub fn font_size(mut self, points: impl Into<f64>) -> Self {
        self.font_size = Some(points.into());
        self
    }
}

impl From<&str> for Span {
    fn from(text: &str) -> Self {
        Span::new(text)
    }
}

impl From<String> for Span {
    fn from(text: String) -> Self {
        Span::new(text)
    }
}

impl Text {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Text { align: Align::Start, frame: Frame::here(), ..Self::default() }
    }

    /// The size of the text in points, before the text size the user chose. The
    /// usual one is 17.
    pub fn font_size(mut self, points: impl Into<f64>) -> Self {
        self.font_size = Some(points.into());
        self
    }

    /// Shorthand for `weight: Weight::Bold`.
    pub fn bold(mut self, bold: bool) -> Self {
        self.weight = if bold { Weight::Bold } else { Weight::Regular };
        self
    }

    /// How bold the text is.
    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    /// The distance from one line to the next, in points.
    pub fn line_height(mut self, points: impl Into<f64>) -> Self {
        self.line_height = Some(points.into());
        self
    }

    /// The name of a font: one of the system, or the `family` of a file that
    /// `uxide.toml` lists under `[[font]]`.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.font = Some(family.into());
        self
    }

    frame_methods!();

    /// The color. Those of the theme, such as `Color::SecondaryText`, follow the
    /// dark mode.
    pub fn color<M>(mut self, color: impl IntoProp<Color, M>) -> Self {
        self.color = Some(color.into_prop());
        self
    }

    /// Like [`color`](Self::color), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn color_with(mut self, color: impl Fn() -> Color + 'static) -> Self {
        self.color = Some(Prop::Dynamic(Rc::new(color)));
        self
    }

    /// Where the lines begin: `Start`, `Center` or `End`.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Ends the text with "…" after so many lines.
    pub fn max_lines(mut self, lines: u32) -> Self {
        self.max_lines = lines;
        self
    }

    /// Lets people select the text, or a part of it, and copy it: for a
    /// number or an address they need elsewhere.
    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    /// Stops the text from growing further with the size that people set in
    /// the system. For a single large number, not for text to read.
    pub fn max_scale(mut self, times: impl Into<f64>) -> Self {
        self.max_scale = Some(times.into());
        self
    }

    /// The text in parts, each with a look of its own. With a closure it can follow
    /// signals.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Price() -> impl IntoView {
    ///     ux! { Text { spans: ["Only ".into(), Span::new("12 €").bold().color(Color::Success)] } }
    /// }
    /// # assert_eq!(uxide::headless::Headless::mount(Price).texts(), ["Only 12 €"]);
    /// ```
    pub fn spans<M>(mut self, spans: impl IntoProp<Vec<Span>, M>) -> Self {
        #[cfg(any(target_os = "android", all(target_arch = "wasm32", not(target_os = "wasi"))))]
        learn::<Text>();
        let spans = spans.into_prop();
        let joined = |spans: Vec<Span>| spans.into_iter().map(|span| span.text).collect::<String>();
        self.content = match &spans {
            Prop::Static(spans) => Prop::Static(joined(spans.clone())),
            Prop::Dynamic(spans) => {
                let spans = spans.clone();
                Prop::Dynamic(Rc::new(move || joined(spans())))
            }
        };
        self.spans = Some(spans);
        self
    }

    #[doc(hidden)]
    pub fn spans_with<S: Into<Vec<Span>>>(self, spans: impl Fn() -> S + 'static) -> Self {
        self.spans(Prop::Dynamic(Rc::new(move || spans().into())))
    }

    /// The text, also from a signal or a closure. A text in quotes does the same:
    /// `Text { "Hello" }`.
    pub fn text<M>(mut self, content: impl IntoProp<String, M>) -> Self {
        self.content = content.into_prop();
        self
    }

    /// Sets text that is recomputed when the signals it reads change.
    #[doc(hidden)]
    pub fn text_with<S: Into<String>>(mut self, compute: impl Fn() -> S + 'static) -> Self {
        self.content = Prop::Dynamic(Rc::new(move || compute().into()));
        self
    }
}

impl IntoView for Text {
    fn into_view(self) -> Node {
        Node::Text(self)
    }
}

/// A tappable button.
#[derive(Default)]
pub struct Button {
    pub label: TextSource,
    pub on_click: Option<Rc<dyn Fn()>>,
    pub disabled: Prop<bool>,
    pub frame: Frame,
}

impl Button {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// Runs when the user taps or clicks.
    #[track_caller]
    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(crate::context::handler("on_click", handler)));
        self
    }

    frame_methods!();

    /// Whether it is grey and does not react.
    pub fn disabled<M>(mut self, disabled: impl IntoProp<bool, M>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }

    /// Like [`disabled`](Self::disabled), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn disabled_with(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Prop::Dynamic(Rc::new(disabled));
        self
    }

    /// What the button says. A text in quotes does the same: `Button { "Save" }`.
    pub fn text<M>(mut self, label: impl IntoProp<String, M>) -> Self {
        self.label = label.into_prop();
        self
    }

    /// Sets a label that is recomputed when the signals it reads change.
    #[doc(hidden)]
    pub fn text_with<S: Into<String>>(mut self, compute: impl Fn() -> S + 'static) -> Self {
        self.label = Prop::Dynamic(Rc::new(move || compute().into()));
        self
    }
}

impl IntoView for Button {
    fn into_view(self) -> Node {
        learn::<Button>();
        Node::Button(self)
    }
}

/// A single-line text field, bound both ways to a `Signal<String>`: typing
/// changes the signal, and changing the signal changes the field.
#[derive(Default)]
pub struct TextInput {
    pub value: Option<Signal<String>>,
    pub placeholder: String,
    /// Hides the typed characters, for passwords.
    pub secure: bool,
    /// Which keyboard to show.
    pub keyboard: Keyboard,
    /// What the field holds, so the system can offer to fill it in.
    pub content: Option<ContentType>,
    /// Several lines that grow with the text, instead of one.
    pub multiline: bool,
    /// With `multiline`: how many lines are shown before the text scrolls. 0 is all of them.
    pub max_lines: u32,
    /// Takes the keyboard as soon as it appears.
    pub autofocus: bool,
    /// Turns off automatic capital letters and corrections, for codes and names.
    pub plain: bool,
    /// No line, frame, background or space around the text.
    pub bare: bool,
    /// In points; the size of ordinary text when `None`.
    pub font_size: Option<f64>,
    pub weight: Weight,
    /// A font family for this field alone; the theme's font otherwise.
    pub font: Option<String>,
    /// Runs when the user presses return.
    pub on_submit: Option<Rc<dyn Fn()>>,
    pub focus: Option<Focus>,
    pub on_focus: Option<Rc<dyn Fn()>>,
    pub on_blur: Option<Rc<dyn Fn()>>,
    /// What the return key of the keyboard says.
    pub return_key: Option<ReturnKey>,
    pub frame: Frame,
}

/// What the return key of a phone's keyboard says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnKey {
    Done,
    Go,
    Next,
    Search,
    Send,
}

/// The keyboard a text field shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Keyboard {
    #[default]
    Text,
    /// Digits only.
    Number,
    /// Digits and a decimal separator.
    Decimal,
    Email,
    Phone,
    Url,
}

/// What a text field holds, for the system's autofill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    Name,
    Email,
    Password,
    NewPassword,
    OneTimeCode,
}

impl TextInput {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// The signal that holds what the user entered. Setting the signal changes the
    /// element.
    pub fn value(mut self, value: Signal<String>) -> Self {
        self.value = Some(value);
        self
    }

    /// What the empty field says. A screen reader takes it as the name of the
    /// field.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Hides what is typed, for passwords.
    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = secure;
        self
    }

    /// Which keyboard opens on a phone.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        self.keyboard = keyboard;
        self
    }

    /// What the field is for, so that the system can fill it in: a name, a code
    /// from a message, a password.
    pub fn content(mut self, content: ContentType) -> Self {
        self.content = Some(content);
        self
    }

    /// Lets the text have several lines. The field grows with them.
    pub fn multiline(mut self, multiline: bool) -> Self {
        self.multiline = multiline;
        self
    }

    /// How far a `multiline` field grows before the text scrolls in it, as in a chat.
    pub fn max_lines(mut self, lines: u32) -> Self {
        self.max_lines = lines;
        self
    }

    /// Opens the keyboard for this field when it appears.
    pub fn autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// Turns off automatic capital letters and corrections, for codes and names.
    pub fn plain(mut self, plain: bool) -> Self {
        self.plain = plain;
        self
    }

    /// Without the line, the frame, the background and the space around the
    /// text, for a look of your own: put it into a `View` or a `Row`.
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// The size of the text in points, before the text size the user chose. The
    /// usual one is 17.
    pub fn font_size(mut self, points: impl Into<f64>) -> Self {
        self.font_size = Some(points.into());
        self
    }

    /// How heavy the text is.
    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    /// The name of a font, such as `"monospace"` for code.
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.font = Some(family.into());
        self
    }

    frame_methods!();

    /// Runs when the user presses the return key.
    #[track_caller]
    pub fn on_submit(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_submit = Some(Rc::new(crate::context::handler("on_submit", handler)));
        self
    }

    /// Moves the focus from code; see [`focus_handle`](crate::focus_handle).
    pub fn focus(mut self, focus: Focus) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Runs when the cursor comes into the field.
    pub fn on_focus(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_focus = Some(bound(handler));
        self
    }

    /// Runs when the cursor leaves the field, to check what was typed.
    pub fn on_blur(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_blur = Some(bound(handler));
        self
    }

    /// What the return key of a phone's keyboard says.
    pub fn return_key(mut self, key: ReturnKey) -> Self {
        self.return_key = Some(key);
        self
    }

    /// For backends: call it when the field gets or loses the focus.
    pub fn focus_changed(&self) -> impl Fn(bool) + 'static {
        let (focus, on_focus, on_blur) = (self.focus, self.on_focus.clone(), self.on_blur.clone());
        move |has_it| {
            if let Some(focus) = focus {
                focus.report(has_it);
            }
            if let Some(handler) = if has_it { &on_focus } else { &on_blur } {
                handler();
            }
        }
    }
}

impl IntoView for TextInput {
    fn into_view(self) -> Node {
        learn::<TextInput>();
        Node::TextInput(self)
    }
}

/// A picture from the network (`https://...`), from a file the user picked, or
/// from the app's assets (a name).
///
/// Pictures from the network stay on the device as long as their server allows,
/// and are shown from there without a connection. They are decoded for the size
/// on screen, so give large ones a `width` or a `height`.
#[derive(Default)]
pub struct Image {
    pub source: Prop<String>,
    pub corner_radius: f64,
    /// Shown until the picture is there; the surface color by default.
    pub placeholder: Option<Color>,
    /// Headers sent when fetching the image, such as `Authorization`.
    pub headers: Vec<(String, String)>,
    /// What the picture shows, for screen readers.
    pub alt: String,
    pub on_load: Option<Rc<dyn Fn()>>,
    pub on_error: Option<Rc<dyn Fn()>>,
    pub frame: Frame,
}

impl Image {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// The address of the picture, also of one in the app:
    /// `asset("images/empty.png")`.
    pub fn source<M>(mut self, source: impl IntoProp<String, M>) -> Self {
        self.source = source.into_prop();
        self
    }

    /// Another picture whenever a signal it reads changes, as in the rows of
    /// a [`List`].
    #[doc(hidden)]
    pub fn source_with<S: Into<String>>(mut self, source: impl Fn() -> S + 'static) -> Self {
        self.source = Prop::Dynamic(Rc::new(move || source().into()));
        self
    }

    /// The color shown until the picture is there. With any `appear`
    /// the picture then fades in; in a browser its color does so with it.
    pub fn placeholder(mut self, color: Color) -> Self {
        self.placeholder = Some(color);
        self
    }

    /// How round the corners of the picture are, in points.
    pub fn corner_radius(mut self, points: impl Into<f64>) -> Self {
        self.corner_radius = points.into();
        self
    }

    /// Says what the picture shows, for people who use a screen reader.
    pub fn alt(mut self, text: impl Into<String>) -> Self {
        self.alt = text.into();
        self
    }

    /// Runs when a picture from the network is on screen.
    #[track_caller]
    pub fn on_load(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_load = Some(Rc::new(crate::context::handler("on_load", handler)));
        self
    }

    /// Runs when the picture could not be loaded, to show something else.
    #[track_caller]
    pub fn on_error(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_error = Some(Rc::new(crate::context::handler("on_error", handler)));
        self
    }

    /// Adds a header to the request for the image.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    frame_methods!();
}

impl IntoView for Image {
    fn into_view(self) -> Node {
        learn::<Image>();
        Node::Image(self)
    }
}

/// The signal that a control shows and changes. Without `checked` and `on_change` it is that of the
/// app. With them it is one of its own, that follows what is saved and tells what the user wants.
pub(crate) fn wish(
    value: Option<Signal<bool>>,
    checked: Option<Prop<bool>>,
    on_change: Option<Rc<dyn Fn(bool)>>,
) -> Option<Signal<bool>> {
    if checked.is_none() && on_change.is_none() {
        return value;
    }
    let own = value.filter(|_| checked.is_none());
    let own = own.or_else(|| checked.is_none().then(|| signal(false)));
    let saved = checked.unwrap_or_else(|| Prop::Dynamic(Rc::new(move || own.is_some_and(|own| own.get()))));
    let shown = signal(untrack(|| saved.current()));
    let follow = move |now| {
        if shown.with_untracked(|shown| *shown != now) {
            shown.set(now);
        }
    };
    saved.bind(follow);
    effect(move || {
        let wanted = shown.get();
        untrack(|| {
            if wanted == saved.current() {
                return;
            }
            if let Some(own) = own {
                own.set(wanted);
            }
            if let Some(run) = &on_change {
                run(wanted);
            }
            // It is saved by now, or it goes back until it is.
            follow(saved.current());
        });
    });
    Some(shown)
}

/// An on/off toggle: bound both ways to a `Signal<bool>`, or for something that is saved elsewhere.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Lock() -> impl IntoView {
///     let locked = signal(false); // What is saved.
///     let change = move |wanted| {
///         Biometrics::unlock("Change the lock", "Code").or(|| false).then(move |is_owner| {
///             if is_owner {
///                 locked.set(wanted);
///             }
///         });
///     };
///     ux! { Row { Text { "Lock the app: {locked}" } Switch { checked: locked, on_change: change } } }
/// }
/// # let app = uxide::headless::Headless::mount(Lock);
/// # app.toggle(0);
/// # assert_eq!(app.texts(), ["Lock the app: false"]);
/// # app.reply_native("Biometrics.unlock", true);
/// # assert_eq!(app.texts(), ["Lock the app: true"]);
/// ```
#[derive(Default)]
pub struct Switch {
    pub value: Option<Signal<bool>>,
    pub checked: Option<Prop<bool>>,
    pub on_change: Option<Rc<dyn Fn(bool)>>,
    pub frame: Frame,
}

impl Switch {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// The signal that says whether it is on. The user changes it, and so can the
    /// app.
    pub fn value(mut self, value: Signal<bool>) -> Self {
        self.value = Some(value);
        self
    }

    /// Whether it is on, for something that is saved elsewhere, such as in a database or
    /// on a server: it shows this and nothing else. When the user changes it, [`on_change`](Self::on_change)
    /// is told, and it goes back until this has the new value.
    pub fn checked<M>(mut self, checked: impl IntoProp<bool, M>) -> Self {
        self.checked = Some(checked.into_prop());
        self
    }

    /// Like [`checked`](Self::checked), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn checked_with(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.checked = Some(Prop::Dynamic(Rc::new(checked)));
        self
    }

    /// Runs with what the user wants, and not when the app changes it.
    #[track_caller]
    pub fn on_change(mut self, handler: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(crate::context::handler_with("on_change", handler)));
        self
    }

    frame_methods!();
}

impl IntoView for Switch {
    fn into_view(mut self) -> Node {
        self.value = wish(self.value, self.checked.take(), self.on_change.take());
        learn::<Switch>();
        Node::Switch(self)
    }
}

/// An animated "busy" indicator.
#[derive(Default)]
pub struct Spinner {
    pub frame: Frame,
}

impl Spinner {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here() }
    }

    frame_methods!();
}

/// A small outline drawing: one of [`crate::icons`], or any SVG path made
/// for a 24x24 grid.
#[derive(Default)]
pub struct Icon {
    /// SVG path data (the `d` attribute).
    pub path: String,
    /// Width and height, in points; 24 by default.
    pub size: f64,
    /// The line's thickness on the 24x24 grid; 2 by default.
    pub stroke: f64,
    /// The text color by default.
    pub color: Option<Prop<Color>>,
    pub frame: Frame,
}

impl Icon {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Icon { size: 24.0, stroke: 2.0, frame: Frame::here(), ..Self::default() }
    }

    /// The drawing as the path of an SVG on a square of 24 by 24. `icons` has some.
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    /// As wide and as high as this, in points.
    pub fn size(mut self, points: impl Into<f64>) -> Self {
        self.size = points.into();
        self
    }

    /// How thick the lines are, on the square of 24 by 24.
    pub fn stroke(mut self, width: impl Into<f64>) -> Self {
        self.stroke = width.into();
        self
    }

    /// The color. Those of the theme, such as `Color::SecondaryText`, follow the
    /// dark mode.
    pub fn color<M>(mut self, color: impl IntoProp<Color, M>) -> Self {
        self.color = Some(color.into_prop());
        self
    }

    /// Like [`color`](Self::color), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn color_with(mut self, color: impl Fn() -> Color + 'static) -> Self {
        self.color = Some(Prop::Dynamic(Rc::new(color)));
        self
    }

    frame_methods!();
}

impl IntoView for Icon {
    fn into_view(self) -> Node {
        learn::<Icon>();
        Node::Icon(self)
    }
}

/// A drawing of your own, such as a chart. `shapes` gets the size of the
/// canvas and runs again when that or a signal it reads changes.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Bars(values: Signal<Vec<f64>>) -> impl IntoView {
///     ux! {
///         Canvas {
///             height: 120,
///             label: "Sales in 2026",
///             shapes: move |size: Size| {
///                 let step = size.width / values.with(Vec::len) as f64;
///                 values.get().iter().enumerate()
///                     .map(|(index, value)| Shape::bar(index as f64 * step, size.height - value, step - 4.0, *value))
///                     .collect()
///             },
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Bars { values: signal(vec![20.0, 80.0]) } });
/// # assert_eq!(app.shapes("Sales in 2026").len(), 2);
/// ```
#[derive(Default, Clone)]
pub struct Canvas {
    pub shapes: Option<Rc<dyn Fn(Size) -> Vec<Shape>>>,
    pub on_hold: Option<Rc<dyn Fn(Option<Point>)>>,
    pub frame: Frame,
}

impl Canvas {
    /// The height of a canvas that has neither a `height` nor `grow`.
    pub const HEIGHT: f64 = 200.0;

    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// What to draw on a canvas of this size.
    pub fn shapes(mut self, shapes: impl Fn(Size) -> Vec<Shape> + 'static) -> Self {
        self.shapes = Some(Rc::new(shapes));
        self
    }

    /// Like [`shapes`](Self::shapes), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn shapes_with(self, shapes: impl Fn() -> Vec<Shape> + 'static) -> Self {
        self.shapes(move |_| shapes())
    }

    /// Runs while a finger rests on the canvas and moves over it, with its
    /// place, and with `None` when it leaves. A quick swipe still scrolls.
    pub fn on_hold(mut self, handler: impl Fn(Option<Point>) + 'static) -> Self {
        self.on_hold = Some(Rc::new(handler));
        self
    }

    /// Keeps `show` in sync with the shapes for the canvas's size. For
    /// backends, which set `size` when the platform has measured the view.
    pub fn bind(&self, size: Signal<Size>, show: impl Fn(Vec<Shape>) + 'static) {
        let shapes = self.shapes.clone();
        effect(move || {
            let size = size.get();
            if let Some(shapes) = &shapes
                && size.width > 0.0
                && size.height > 0.0
            {
                show(shapes(size));
            }
        });
    }

    frame_methods!();
}

impl IntoView for Canvas {
    fn into_view(mut self) -> Node {
        if self.frame.height.is_none() && self.frame.grow == 0.0 {
            self.frame.height = Some(Prop::Static(Canvas::HEIGHT));
        }
        learn::<Canvas>();
        Node::Canvas(self)
    }
}

impl IntoView for Spinner {
    fn into_view(self) -> Node {
        learn::<Spinner>();
        Node::Spinner(self)
    }
}

/// The name of what swiping a row does, and its handler.
pub type SwipeAction = (String, Rc<dyn Fn(usize)>);

/// The lines between the rows of a `List`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Separators {
    None,
    /// The way the platform draws them.
    Usual,
    /// From so many points after the start of a row to its end.
    Inset(f64),
}

impl From<bool> for Separators {
    fn from(shown: bool) -> Separators {
        if shown { Separators::Usual } else { Separators::None }
    }
}

/// A long, scrolling list that only creates the rows that fit on screen and
/// reuses them while scrolling. Each row is built once around a signal; to
/// show another item the list just sets that signal.
///
/// It takes all the height its parent has left.
#[derive(Default)]
pub struct List {
    /// How many rows there are; the list reloads when this changes.
    pub count: Prop<usize>,
    /// Builds one reusable row. The signal holds the index it shows now.
    pub row: Option<Rc<dyn Fn(Signal<usize>) -> Node>>,
    /// Runs when a row is tapped, with its index.
    pub on_select: Option<Rc<dyn Fn(usize)>>,
    /// What swiping a row to its start does: a name and a handler.
    pub on_swipe: Option<SwipeAction>,
    /// What dragging a row to another place does, with both indexes.
    pub on_move: Option<Rc<dyn Fn(usize, usize)>>,
    pub separators: Option<Separators>,
    /// The space around the content of each row, in points: 12 above and
    /// below and 16 at the sides when `None`.
    pub row_padding: Option<f64>,
    /// How many items stand side by side; a plain list when `None`.
    pub columns: Option<Prop<usize>>,
    /// The space between items in columns.
    pub gap: f64,
    pub refresh: Refresh,
    pub scrolling: Scrolling,
    pub frame: Frame,
}

/// Where the row at `index` is after another one went from `from` to `to`.
#[cfg_attr(not(any(target_os = "ios", all(target_arch = "wasm32", not(target_os = "wasi")))), allow(dead_code))]
pub(crate) fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if (from..=to).contains(&index) {
        index - 1
    } else if (to..from).contains(&index) {
        index + 1
    } else {
        index
    }
}

impl List {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Self { frame: Frame::here(), ..Self::default() }
    }

    /// How many rows the list has, also from a signal or a closure.
    pub fn count<M>(mut self, count: impl IntoProp<usize, M>) -> Self {
        self.count = count.into_prop();
        self
    }

    /// Like [`count`](Self::count), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn count_with(mut self, count: impl Fn() -> usize + 'static) -> Self {
        self.count = Prop::Dynamic(Rc::new(count));
        self
    }

    frame_methods!();

    /// Sets the row builder. It runs once per reusable row, not once per
    /// item: read the index signal inside reactive texts and properties.
    pub fn row<V: IntoView>(mut self, row: impl Fn(Signal<usize>) -> V + 'static) -> Self {
        let context = Context::current();
        self.row = Some(Rc::new(move |index| context.run(|| row(index).into_view())));
        self
    }

    /// Runs with the index of the row that the user taps.
    #[track_caller]
    pub fn on_select(mut self, handler: impl Fn(usize) + 'static) -> Self {
        self.on_select = Some(Rc::new(crate::context::handler_with("on_select", handler)));
        self
    }

    /// Lets the user swipe a row away, usually to delete it:
    /// `on_swipe: ("Delete", move |index| remove(index))`. The name is shown
    /// behind the row, and is how a screen reader offers it.
    #[track_caller]
    pub fn on_swipe<F: Fn(usize) + 'static>(mut self, (name, handler): (impl Into<String>, F)) -> Self {
        self.on_swipe = Some((name.into(), Rc::new(crate::context::handler_with("on_swipe", handler))));
        self
    }

    /// Lets the user drag a row to another place, after resting a finger on
    /// it. The handler gets the old and the new index and moves the item in
    /// the data: `on_move: move |from, to| songs.update(|songs| { let song =
    /// songs.remove(from); songs.insert(to, song); })`. Without that the row
    /// goes back. Screen readers and keyboards can move rows as well.
    #[track_caller]
    pub fn on_move(mut self, handler: impl Fn(usize, usize) + 'static) -> Self {
        let handler = crate::context::handler_with("on_move", move |(from, to)| handler(from, to));
        self.on_move = Some(Rc::new(move |from, to| handler((from, to))));
        self
    }

    /// The lines between rows: `false` for none, or `Separators::Inset(68)` to
    /// start them after a picture.
    pub fn separators(mut self, separators: impl Into<Separators>) -> Self {
        self.separators = Some(separators.into());
        self
    }

    /// The space around the content of each row, in points. With 0 the
    /// background of a row reaches both edges of the list.
    pub fn row_padding(mut self, points: impl Into<f64>) -> Self {
        self.row_padding = Some(points.into());
        self
    }

    /// Shows the items side by side, for photos, products or notes:
    /// `columns: 2`, or `columns: move || if wide() { 4 } else { 2 }`. They
    /// are equally wide, and `count`, `row` and `on_select` still speak of
    /// single items. There are no lines between them and no space around them;
    /// see [`gap`](Self::gap). `on_swipe` and `on_move` are for rows only.
    pub fn columns<M>(mut self, columns: impl IntoProp<usize, M>) -> Self {
        self.columns = Some(columns.into_prop());
        self
    }

    /// Like [`columns`](Self::columns), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn columns_with(mut self, columns: impl Fn() -> usize + 'static) -> Self {
        self.columns = Some(Prop::Dynamic(Rc::new(columns)));
        self
    }

    /// The space between items in [`columns`](Self::columns), and below them,
    /// in points.
    pub fn gap(mut self, points: impl Into<f64>) -> Self {
        self.gap = points.into();
        self
    }

    /// A list whose rows hold several items each.
    fn in_columns(mut self, columns: Prop<usize>) -> List {
        if self.on_swipe.take().is_some() | self.on_move.take().is_some() {
            eprintln!("uxide: a `List` with `columns` has no `on_swipe` and no `on_move`");
        }
        let count = std::mem::take(&mut self.count);
        let (count, columns) = (memo(move || count.current()), memo(move || columns.current().max(1)));
        let (item, on_select, gap) = (self.row.take(), self.on_select.take(), self.gap);
        let place = move |index: Signal<usize>| {
            let mut place = View::new().grow(1);
            if let Some(on_select) = on_select.clone() {
                place = place.on_click(move || on_select(index.get_untracked()));
            }
            if let Some(item) = &item {
                place = place.child(item(index));
            }
            vec![place.into_view()]
        };
        self.count = Prop::Dynamic(Rc::new(move || count.get().div_ceil(columns.get())));
        self.row = Some(Rc::new(move |row| {
            let place = place.clone();
            let places = Node::switch(
                move || columns.get(),
                move |columns| {
                    let place = |column| {
                        let (index, place) = (memo(move || row.get() * columns + column), place.clone());
                        // The last row keeps empty places, so that its items are as wide as the others.
                        let empty = || vec![View::new().grow(1).into_view()];
                        Node::when(move || index.get() < count.get(), move || place(index), empty)
                    };
                    (0..columns).map(place).collect()
                },
            );
            Row::new().gap(gap).padding_bottom(gap).align(Align::Stretch).child(places).into_view()
        }));
        self.row_padding.get_or_insert(0.0);
        self.separators.get_or_insert(Separators::None);
        if let Some(outer) = self.scrolling.handle.take() {
            let inner = crate::scroll_handle();
            outer.bind(move |place| {
                inner.ask(match place {
                    ScrollTo::Row(item) => ScrollTo::Row(item / columns.get_untracked()),
                    place => place,
                });
            });
            self.scrolling.handle = Some(inner);
        }
        self
    }

    /// For backends: the space above and below, and at the sides.
    pub fn row_space(&self) -> (f64, f64) {
        self.row_padding.map_or((12.0, 16.0), |points| (points, points))
    }

    refresh_methods!();
}

impl IntoView for List {
    fn into_view(mut self) -> Node {
        learn::<List>();
        Node::List(match self.columns.take() {
            Some(columns) => self.in_columns(columns),
            None => self,
        })
    }
}

/// A bar of tabs: at the bottom of a phone's screen, and at the side where
/// there is room for it (see [`crate::wide`]). Its children are [`Tab`]s. Use
/// it as the root of the app.
#[derive(Default)]
pub struct Tabs {
    /// The position of the tab on screen, bound both ways.
    pub selected: Option<Signal<usize>>,
    pub children: Vec<Node>,
}

impl Tabs {
    /// An empty one. `ux!` calls this.
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds the position of the tab on screen: tapping a tab changes the
    /// signal, and changing the signal shows another tab.
    pub fn selected(mut self, selected: Signal<usize>) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Adds a `Tab` after the others.
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.children, child.into_view());
        self
    }
}

impl IntoView for Tabs {
    fn into_view(mut self) -> Node {
        learn::<Tabs>();
        let selected = *self.selected.get_or_insert_with(|| signal(0));
        let tabs = self.children.iter().filter_map(|child| if let Node::Tab(tab) = child { Some(tab) } else { None });
        for (position, tab) in tabs.enumerate() {
            tab.place.placed(selected, position);
        }
        crate::visits::tabs(&mut self);
        Node::Tabs(self)
    }
}

/// One tab of [`Tabs`]: a title, an icon and the screen it shows.
pub struct Tab {
    pub title: String,
    /// The tab's icon: SVG path data, such as one of [`crate::icons`].
    pub icon: String,
    /// A short note on the icon, like a count; none when empty.
    pub badge: Option<Prop<String>>,
    pub children: Vec<Node>,
    /// Lets the children know in which tab they are.
    pub(crate) place: NewTab,
    /// Ends the context in which they do.
    inside: Option<Restore>,
}

impl Default for Tab {
    fn default() -> Self {
        let inside = Some(Restore::later());
        let (title, icon) = (String::new(), String::new());
        Tab { title, icon, badge: None, children: Vec::new(), place: begin_tab(), inside }
    }
}

impl Tab {
    /// The children are to be built between this and `into_view`.
    pub fn new() -> Self {
        Self::default()
    }

    /// What the tab says below its icon.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The drawing above the title, as the path of an SVG; see `icons`.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A few letters on the icon, such as the number of new messages. An empty text
    /// shows none.
    pub fn badge<M>(mut self, badge: impl IntoProp<String, M>) -> Self {
        self.badge = Some(badge.into_prop());
        self
    }

    /// Like [`badge`](Self::badge), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn badge_with<S: Into<String>>(mut self, badge: impl Fn() -> S + 'static) -> Self {
        self.badge = Some(Prop::Dynamic(Rc::new(move || badge().into())));
        self
    }

    /// Adds to the screen of this tab. In `ux!`, write it inside the braces.
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.children, child.into_view());
        self
    }
}

impl IntoView for Tab {
    fn into_view(mut self) -> Node {
        self.inside = None;
        Node::Tab(self)
    }
}

/// A stack of screens with a title bar and a back button. Its children are
/// the first screen; [`crate::push`] adds a screen on top. It is
/// the root of the app, or inside a [`Tab`], a sheet or a part of a screen, such
/// as the area beside a sidebar of your own.
///
/// A screen changes its own title with [`crate::set_title`] and adds buttons
/// with [`crate::header_action`].
pub struct Stack {
    pub header: Header,
    /// Hides the title bar, for screens that draw their own header.
    pub hide_header: bool,
    pub children: Vec<Node>,
    /// Its number in a package.
    #[cfg_attr(not(target_os = "wasi"), allow(dead_code))]
    pub(crate) place: Option<u64>,
    /// Ends the context in which the children see their header.
    inside: Option<Restore>,
}

impl Default for Stack {
    fn default() -> Self {
        let inside = Some(Restore::later());
        let header = Header::new(String::new());
        header.provide();
        let place = begin_stack();
        Stack { header, hide_header: false, children: Vec::new(), place, inside }
    }
}

impl Stack {
    /// The children are to be built between this and `into_view`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Can follow signals.
    pub fn title<M>(self, title: impl IntoProp<String, M>) -> Self {
        let header = self.header;
        title.into_prop().bind(move |title| header.set_title(title));
        self
    }

    /// Like [`title`](Self::title), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn title_with(self, title: impl Fn() -> String + 'static) -> Self {
        let header = self.header;
        effect(move || header.set_title(title()));
        self
    }

    /// A button in the title bar of the first screen:
    /// `action: (icons::PLUS, "New order", move || …)`. The text is what a
    /// screen reader says, or with `None` for the icon what the button shows.
    pub fn action<F: Fn() + 'static>(
        self,
        (icon, label, handler): (impl Into<Option<&'static str>>, impl Into<String>, F),
    ) -> Self {
        self.header.add(icon.into(), label.into(), handler);
        self
    }

    /// Shows the first screen without the bar with the title.
    pub fn hide_header(mut self, hide: bool) -> Self {
        self.hide_header = hide;
        self
    }

    /// Adds to the first screen. In `ux!`, write it inside the braces.
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.children, child.into_view());
        self
    }
}

impl IntoView for Stack {
    fn into_view(mut self) -> Node {
        self.inside = None;
        learn::<Stack>();
        crate::router::begin_stack(&self.header.first_title());
        Node::Stack(self)
    }
}

/// An element implemented by you, separately for each platform. The app's
/// code places it like any other element.
///
/// The simplest way is to write it in each platform's own language, in the
/// app's `ios/`, `android/` and `web/` folders, and name the three here:
///
/// ```ignore
/// Native::new("Rating")
///     .swift("Rating")                         // ios/Rating.swift
///     .kotlin("com.example.app.Rating")        // android/com/example/app/Rating.kt
///     .js("app-rating")                        // web/rating.js
///     .value(stars)                            // a Signal<f64>, both ways
/// ```
///
/// For full control from Rust there are also `ios`, `android` and `web`,
/// which take a function that builds the platform's view.
#[derive(Default, Clone)]
pub struct Native {
    /// Shown in place of the element on platforms without an implementation.
    pub name: String,
    pub frame: Frame,
    /// The Objective-C name of a `UIView` subclass written in Swift.
    pub swift: Option<String>,
    /// The full name of a `View` subclass written in Kotlin or Java.
    pub kotlin: Option<String>,
    /// The tag of a custom element defined in JavaScript.
    pub js: Option<String>,
    /// A number the element shows and changes.
    pub value: Option<Signal<f64>>,
    /// What the element shows, as JSON.
    pub data: Option<Prop<String>>,
    /// Gets what the element reports, as JSON.
    pub on_event: Option<OnEvent>,
    #[cfg(target_os = "ios")]
    pub ios: Option<crate::ios::NativeView>,
    #[cfg(target_os = "android")]
    pub android: Option<crate::android::NativeView>,
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    pub web: Option<crate::web::NativeView>,
    #[cfg(uxide_gtk)]
    pub gtk: Option<crate::gtk::NativeView>,
    #[cfg(uxide_windows)]
    pub windows: Option<crate::windows::NativeView>,
}

impl Native {
    /// `name` is what tests see.
    #[track_caller]
    pub fn new(name: impl Into<String>) -> Self {
        Native { name: name.into(), frame: Frame::here(), ..Self::default() }
    }

    /// The element on iOS: a `UIView` subclass in the app's `ios/` folder,
    /// marked `@objc(Name)`. To exchange a number with [`Native::value`],
    /// give it `@objc var value: Double` and `@objc var onValue: ((Double) -> Void)?`.
    pub fn swift(mut self, class: impl Into<String>) -> Self {
        self.swift = Some(class.into());
        self
    }

    /// The element on Android: a `View` subclass with a `(Context)`
    /// constructor in the app's `android/` folder, by its full name. To
    /// exchange a number with [`Native::value`], give it `setValue(Double)`
    /// and call `Bridge.emit(this, value)`.
    pub fn kotlin(mut self, class: impl Into<String>) -> Self {
        self.kotlin = Some(class.into());
        self
    }

    /// The element on the web: a custom element defined by a script in the
    /// app's `web/` folder, by its tag. To exchange a number with
    /// [`Native::value`], give it a `value` property and dispatch `input`.
    pub fn js(mut self, tag: impl Into<String>) -> Self {
        self.js = Some(tag.into());
        self
    }

    /// Binds a number both ways: the element shows it, and what the user
    /// picks is written back.
    pub fn value(mut self, value: Signal<f64>) -> Self {
        self.value = Some(value);
        self
    }

    /// What the element shows, when a number is not enough: anything with
    /// writes. It arrives as JSON: in Swift give the view
    /// `@objc var data: String`, in Kotlin `fun setData(json: String)`. In
    /// JavaScript the property `data` gets the value itself.
    pub fn data(mut self, data: impl uxv::ToJson) -> Self {
        self.data = Some(Prop::Static(json(&data)));
        self
    }

    /// Runs with what the element reports: any type with `#[derive(Uxv)]`. In Swift
    /// give the view `@objc var onEvent: ((String) -> Void)?` and call it with
    /// JSON, in Kotlin call `Bridge.emit(this, json)`, and in JavaScript
    /// dispatch `new CustomEvent("uxide", { detail: value })`.
    #[track_caller]
    pub fn on_event<T: uxv::Uxv>(mut self, handler: impl Fn(T) + 'static) -> Self {
        let name = self.name.clone();
        let handler = crate::context::handler_with("on_event", handler);
        self.on_event = Some(Rc::new(move |json| match crate::data::told(json) {
            Ok(event) => handler(event),
            Err(error) => {
                panic!("`{name}` reported {json}, which is not a `{}`: {error}", std::any::type_name::<T>())
            }
        }));
        self
    }

    /// Like `data`, sent again when the signals it reads change.
    pub fn data_with<T: uxv::ToJson>(mut self, data: impl Fn() -> T + 'static) -> Self {
        self.data = Some(Prop::Dynamic(Rc::new(move || json(&data()))));
        self
    }

    frame_methods!();
}

/// Runs with what a native element reports, as JSON.
pub type OnEvent = Rc<dyn Fn(&str)>;

fn json(data: &impl uxv::ToJson) -> String {
    crate::data::text_of(data)
}

impl IntoView for Native {
    fn into_view(self) -> Node {
        learn::<Native>();
        Node::Native(self)
    }
}
