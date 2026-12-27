//! The base's half: runs a package in the interpreter and builds real elements from what
//! it describes. The backend under them does not know that there is a package.

mod door;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use protocol::{Change, Container, Element, Event, Hue, Paint, Scalar, Value};
use uxide::module::{Anywhere, Arguments, Call, Target};
use uxide::view::{Align, Button, Color, Frame, IntoView, Justify, Node, Prop, Row, Text, View, Weight};
use uxide::{Signal, on_cleanup, signal};

use door::Door;

/// Elements that can be replaced, with how often that has happened.
type Place = Signal<(u64, Rc<Vec<Element>>)>;

struct Inner {
    door: RefCell<Door>,
    values: RefCell<HashMap<u32, Signal<Scalar>>>,
    places: RefCell<HashMap<u32, Place>>,
    waiting: RefCell<VecDeque<Change>>,
    is_applying: Cell<bool>,
    root: Cell<Option<Place>>,
    closed: RefCell<Option<String>>,
    errors: RefCell<Vec<String>>,
}

/// A package that runs.
#[derive(Clone)]
pub struct Base(Rc<Inner>);

impl Base {
    /// Checks the package and gets it ready. Nothing of the app runs yet.
    pub fn load(package: &[u8]) -> Result<Base, String> {
        Ok(Base(Rc::new(Inner {
            door: RefCell::new(Door::open(package)?),
            values: RefCell::default(),
            places: RefCell::default(),
            waiting: RefCell::default(),
            is_applying: Cell::new(false),
            root: Cell::new(None),
            closed: RefCell::default(),
            errors: RefCell::default(),
        })))
    }

    /// Starts the app. Mount what this returns.
    pub fn view(&self) -> Node {
        let root: Place = signal((0, Rc::default()));
        self.0.root.set(Some(root));
        self.send(Event::Start);
        self.children(root)
    }

    /// Why the app has closed, if it has. On a phone the process would end here.
    pub fn closed(&self) -> Option<String> {
        self.0.closed.borrow().clone()
    }

    pub fn errors(&self) -> Vec<String> {
        self.0.errors.borrow().clone()
    }

    /// How many values and places the base keeps for the package.
    pub fn kept(&self) -> usize {
        self.0.values.borrow().len() + self.0.places.borrow().len()
    }

    fn send(&self, event: Event) {
        if self.0.closed.borrow().is_some() {
            return;
        }
        let outcome = self.0.door.borrow_mut().send(&event);
        match outcome {
            Ok(changes) => {
                self.0.waiting.borrow_mut().extend(changes);
                self.apply();
            }
            Err(message) => {
                // What it wanted to change on the screen never leaves its memory.
                self.0.closed.replace(Some(message));
                if let Some(root) = self.0.root.get() {
                    root.update(|(times, elements)| {
                        *times += 1;
                        *elements = Rc::default();
                    });
                }
            }
        }
    }

    /// One after the other. A change that makes the app answer adds to the end.
    fn apply(&self) {
        if self.0.is_applying.replace(true) {
            return;
        }
        loop {
            let next = self.0.waiting.borrow_mut().pop_front();
            let Some(change) = next else { break };
            self.change(change);
        }
        self.0.is_applying.set(false);
    }

    fn change(&self, change: Change) {
        match change {
            Change::Show(elements) => {
                if let Some(root) = self.0.root.get() {
                    root.set((1, Rc::new(elements)));
                }
            }
            Change::Set(id, value) => {
                let own = self.0.values.borrow().get(&id).copied();
                match own {
                    Some(own) => own.set(value),
                    None => self.error(format!("there is no value {id}")),
                }
            }
            Change::Children(id, elements) => {
                let own = self.0.places.borrow().get(&id).copied();
                match own {
                    Some(own) => own.update(|(times, old)| {
                        *times += 1;
                        *old = Rc::new(elements);
                    }),
                    None => self.error(format!("there is no place {id}")),
                }
            }
            Change::Timer { id, milliseconds } => {
                let base = self.clone();
                uxide::after(milliseconds, move || base.send(Event::Done(id)));
            }
            Change::Call { id, module, swift, kotlin, js, function, arguments } => {
                let target = Target {
                    module: name(module),
                    swift: name(swift),
                    kotlin: name(kotlin),
                    js: name(js),
                    function: name(function),
                    here: true,
                };
                let arguments: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(&arguments).unwrap_or_default();
                let arguments = arguments.iter().fold(Arguments::default(), |all, (name, value)| all.with(name, value));
                let base = self.clone();
                // The package knows the type of the answer; here it is only passed on.
                Call::<Anywhere, String>::new(target, arguments, |answer| Ok(answer.to_string()))
                    .then(move |answer| base.send(Event::Answer(id, answer)));
            }
            Change::Error(message) => self.error(message),
        }
    }

    fn error(&self, message: String) {
        self.0.errors.borrow_mut().push(message);
    }

    fn children(&self, place: Place) -> Node {
        let base = self.clone();
        Node::switch(
            move || place.with(|(times, _)| *times),
            move |_| {
                let elements = place.with_untracked(|(_, elements)| elements.clone());
                elements.iter().map(|element| base.element(element)).collect()
            },
        )
    }

    fn element(&self, element: &Element) -> Node {
        match element {
            Element::Container(container) if container.is_row => self.container(Row::new(), container),
            Element::Container(container) => self.container(View::new(), container),
            Element::Text { content, font_size, weight, color, align, max_lines, frame } => {
                let mut text = Text::new();
                text.content = self.prop(content, string);
                text.font_size = *font_size;
                text.weight = [Weight::Regular, Weight::Medium, Weight::Semibold, Weight::Bold][usize::from(*weight)];
                text.color = color.as_ref().map(|value| self.prop(value, paint));
                text.align = align_of(*align);
                text.max_lines = *max_lines;
                self.frame(&mut text.frame, frame);
                text.into_view()
            }
            Element::Button { label, on_click, disabled, frame } => {
                let mut button = Button::new();
                button.label = self.prop(label, string);
                button.on_click = self.click(*on_click);
                button.disabled = self.prop(disabled, boolean);
                self.frame(&mut button.frame, frame);
                button.into_view()
            }
            Element::Place(id, elements) => {
                let (id, place) = (*id, signal((0, Rc::new(elements.clone()))));
                self.0.places.borrow_mut().insert(id, place);
                let base = self.clone();
                on_cleanup(move || {
                    base.0.places.borrow_mut().remove(&id);
                });
                self.children(place)
            }
        }
    }

    fn container<C: Holds>(&self, mut element: C, container: &Container) -> Node {
        let background = container.background.as_ref().map(|value| self.prop(value, |now| paint(now).into()));
        let disabled = container.disabled.as_ref().map(|value| self.prop(value, boolean));
        let children = container.children.iter().map(|child| self.element(child)).collect();
        element.fill(container, background, self.click(container.on_click), disabled, children);
        self.frame(element.frame(), &container.frame);
        element.into_view()
    }

    fn click(&self, id: Option<u32>) -> Option<Rc<dyn Fn()>> {
        let (id, base) = (id?, self.clone());
        Some(Rc::new(move || base.send(Event::Click(id))))
    }

    fn frame(&self, own: &mut Frame, frame: &protocol::Frame) {
        let number = |value: &Option<Value>| value.as_ref().map(|value| self.prop(value, number));
        own.grow = frame.grow;
        own.width = number(&frame.width);
        own.height = number(&frame.height);
        own.opacity = number(&frame.opacity);
        own.label = frame.label.as_ref().map(|value| self.prop(value, string));
    }

    /// One that can change becomes a signal, so the backend ties it to one native
    /// property as always.
    fn prop<T: Clone + 'static>(&self, value: &Value, read: fn(&Scalar) -> T) -> Prop<T> {
        let (id, now) = match value {
            Value::Fixed(value) => return Prop::Static(read(value)),
            Value::Live(id, now) => (*id, signal(now.clone())),
        };
        self.0.values.borrow_mut().insert(id, now);
        let base = self.clone();
        on_cleanup(move || {
            base.0.values.borrow_mut().remove(&id);
        });
        Prop::Dynamic(Rc::new(move || now.with(read)))
    }
}

/// `View` and `Row` have the same fields, but are two types.
trait Holds: IntoView {
    fn fill(
        &mut self,
        container: &Container,
        background: Option<Prop<uxide::Fill>>,
        on_click: Option<Rc<dyn Fn()>>,
        disabled: Option<Prop<bool>>,
        children: Vec<Node>,
    );
    fn frame(&mut self) -> &mut Frame;
}

macro_rules! holds {
    ($($name:ident)*) => { $(
        impl Holds for $name {
            fn fill(
                &mut self,
                container: &Container,
                background: Option<Prop<uxide::Fill>>,
                on_click: Option<Rc<dyn Fn()>>,
                disabled: Option<Prop<bool>>,
                children: Vec<Node>,
            ) {
                let [x, y, top, bottom, start, end] = container.sides;
                self.padding = uxide::view::Padding { all: container.padding, x, y, top, bottom, start, end };
                self.gap = container.gap;
                self.corner_radius = container.corner_radius;
                self.border = container.border;
                self.align = align_of(container.align);
                self.justify =
                    [Justify::Start, Justify::Center, Justify::End, Justify::SpaceBetween][usize::from(container.justify)];
                self.background = background;
                self.on_click = on_click;
                self.disabled = disabled;
                self.children = children;
            }

            fn frame(&mut self) -> &mut Frame {
                &mut self.frame
            }
        }
    )* };
}
holds! { View Row }

fn align_of(align: u8) -> Align {
    [Align::Start, Align::Center, Align::End, Align::Stretch][usize::from(align)]
}

fn string(value: &Scalar) -> String {
    let Scalar::Text(text) = value else { return String::new() };
    text.clone()
}

fn boolean(value: &Scalar) -> bool {
    matches!(value, Scalar::Bool(true))
}

fn number(value: &Scalar) -> f64 {
    let Scalar::Number(number) = value else { return 0.0 };
    *number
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

fn paint(value: &Scalar) -> Color {
    let Scalar::Paint(Paint { hue, alpha }) = value else { return Color::Clear };
    let color = match hue {
        Hue::Role(role) => ROLES.get(usize::from(*role)).copied().unwrap_or(Color::Text),
        Hue::Custom(own) => Color::Custom(name(own.clone())),
        Hue::Rgb(red, green, blue) => Color::Rgb(*red, *green, *blue),
    };
    color.alpha(*alpha)
}

/// Names of modules, functions and colors are `&'static str` in Uxide. There are few of
/// them, so each is kept once for as long as the app runs.
fn name(name: String) -> &'static str {
    thread_local! {
        static NAMES: RefCell<HashSet<&'static str>> = RefCell::default();
    }
    NAMES.with_borrow_mut(|names| match names.get(name.as_str()) {
        Some(known) => known,
        None => {
            let kept: &'static str = name.leak();
            names.insert(kept);
            kept
        }
    })
}
