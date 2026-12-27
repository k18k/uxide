//! The package's half: takes the elements of an app apart into data, and hands the
//! answers and taps of the base to the closures that wait for them.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use protocol::{Change, Container, Element, Event, Hue, Paint, Passed, Question, Reply, Scalar, Value};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uxide::module::{Cancel, NativeCall};
use uxide::view::{self, Color, Node, Prop};
use uxide::{
    BuildScreen, Confirmed, Dialog, Fill, HttpDone, Platform, Request, Scope, Signal, effect, on_cleanup, set_platform,
    signal,
};

type Receive = Rc<dyn Fn(&str)>;
type Write = Rc<dyn Fn(&[u8])>;

#[derive(Default)]
struct State {
    last: Cell<u32>,
    changes: RefCell<Vec<Change>>,
    handlers: RefCell<HashMap<u32, Rc<dyn Fn()>>>,
    timers: RefCell<HashMap<u32, Box<dyn FnOnce()>>>,
    calls: RefCell<HashMap<u32, Receive>>,
    mounted: RefCell<HashMap<u32, Scope>>,
    /// What takes a new value of a signal of the base.
    signals: RefCell<HashMap<u32, Write>>,
}

thread_local! {
    static STATE: Rc<State> = Rc::default();
}

fn state() -> Rc<State> {
    STATE.with(Rc::clone)
}

fn fresh() -> u32 {
    let state = state();
    state.last.set(state.last.get() + 1);
    state.last.get()
}

fn tell(change: Change) {
    state().changes.borrow_mut().push(change);
}

/// Never silent: a part of the app that does not show would be worse than none.
fn missing(what: &str) -> ! {
    panic!("`{what}` cannot cross the boundary yet")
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

fn paint(color: Color) -> Scalar {
    let (color, alpha) = color.parts();
    let hue = match color {
        Color::Custom(name) => Hue::Custom(name.into()),
        Color::Rgb(red, green, blue) => Hue::Rgb(red, green, blue),
        role => Hue::Role(ROLES.iter().position(|own| *own == role).unwrap_or(0) as u8),
    };
    Scalar::Paint(Paint { hue, alpha })
}

fn fill(fill: Fill) -> Scalar {
    match fill {
        Fill::Color(color) => paint(color),
        Fill::Gradient(_) => missing("Gradient"),
    }
}

/// A property. One that depends on signals gets an effect, which sends each new value.
fn value<T: Clone + 'static>(prop: &Prop<T>, scalar: fn(T) -> Scalar) -> Value {
    let compute = match prop {
        Prop::Static(value) => return Value::Fixed(scalar(value.clone())),
        Prop::Dynamic(compute) => compute.clone(),
    };
    let id = fresh();
    let first = Rc::new(RefCell::new(None));
    let (slot, is_known) = (first.clone(), Cell::new(false));
    effect(move || {
        let now = scalar(compute());
        if is_known.replace(true) {
            tell(Change::Set(id, now));
        } else {
            slot.replace(Some(now));
        }
    });
    let now = first.take().expect("an effect runs at once");
    Value::Live(id, now)
}

fn handler(run: &Option<Rc<dyn Fn()>>) -> Option<u32> {
    let run = run.clone()?;
    let id = fresh();
    state().handlers.borrow_mut().insert(id, run);
    on_cleanup(move || {
        let _gone = state().handlers.borrow_mut().remove(&id);
    });
    Some(id)
}

fn frame(frame: &view::Frame) -> protocol::Frame {
    let others = [
        ("min_width", frame.min_width.is_some()),
        ("max_width", frame.max_width.is_some()),
        ("offset_x", frame.offset_x.is_some()),
        ("offset_y", frame.offset_y.is_some()),
        ("scale", frame.scale.is_some()),
        ("rotate", frame.rotate.is_some()),
        ("flip", frame.flip.is_some()),
        ("spin", frame.spin.is_some()),
        ("pulse", frame.pulse.is_some()),
        ("animate", frame.animate.is_some()),
        ("appear", frame.appear.is_some()),
        ("disappear", frame.disappear.is_some()),
        ("selected", frame.selected.is_some()),
    ];
    if let Some((name, _)) = others.iter().find(|(_, is_set)| *is_set) {
        missing(name);
    }
    protocol::Frame {
        grow: frame.grow,
        width: frame.width.as_ref().map(|prop| value(prop, Scalar::Number)),
        height: frame.height.as_ref().map(|prop| value(prop, Scalar::Number)),
        opacity: frame.opacity.as_ref().map(|prop| value(prop, Scalar::Number)),
        label: frame.label.as_ref().map(|prop| value(prop, Scalar::Text)),
    }
}

/// `View` and `Row` have the same fields, but are two types.
macro_rules! container {
    ($element:expr, $is_row:expr) => {{
        let element = $element;
        let others = [
            ("on_long_press", element.on_long_press.is_some()),
            ("on_drag", element.on_drag.is_some()),
            ("on_pinch", element.on_pinch.is_some()),
            ("shadow", element.shadow != 0.0),
            ("wrap", element.wrap),
            ("animate_layout", element.animate_layout.is_some()),
            ("border_color", element.border_color.is_some()),
            ("corner_radius_top", element.corner_radius_top.is_some()),
            ("corner_radius_bottom", element.corner_radius_bottom.is_some()),
            ("a border on one side", element.borders != view::Padding::default()),
        ];
        if let Some((name, _)) = others.iter().find(|(_, is_set)| *is_set) {
            missing(name);
        }
        let padding = &element.padding;
        Element::Container(Box::new(Container {
            is_row: $is_row,
            padding: padding.all,
            sides: [padding.x, padding.y, padding.top, padding.bottom, padding.start, padding.end],
            gap: element.gap,
            corner_radius: element.corner_radius,
            border: element.border,
            background: element.background.as_ref().map(|prop| value(prop, fill)),
            align: element.align as u8,
            justify: element.justify as u8,
            on_click: handler(&element.on_click),
            disabled: element.disabled.as_ref().map(|prop| value(prop, Scalar::Bool)),
            children: describe_all(&element.children),
            frame: frame(&element.frame),
        }))
    }};
}

fn describe_all(nodes: &[Node]) -> Vec<Element> {
    let mut elements = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Node::Fragment(nodes) => elements.extend(describe_all(nodes)),
            node => elements.push(describe(node)),
        }
    }
    elements
}

fn describe(node: &Node) -> Element {
    match node {
        Node::View(view) => container!(view, false),
        Node::Row(row) => container!(row, true),
        Node::Text(text) => {
            let others = [
                ("line_height", text.line_height.is_some()),
                ("font", text.font.is_some()),
                ("max_scale", text.max_scale.is_some()),
                ("selectable", text.selectable),
            ];
            if let Some((name, _)) = others.iter().find(|(_, is_set)| *is_set) {
                missing(name);
            }
            Element::Text {
                content: value(&text.content, Scalar::Text),
                font_size: text.font_size,
                weight: text.weight as u8,
                color: text.color.as_ref().map(|prop| value(prop, paint)),
                align: text.align as u8,
                max_lines: text.max_lines,
                frame: frame(&text.frame),
            }
        }
        Node::Button(button) => Element::Button {
            label: value(&button.label, Scalar::Text),
            on_click: handler(&button.on_click),
            disabled: value(&button.disabled, Scalar::Bool),
            frame: frame(&button.frame),
        },
        Node::Dynamic(dynamic) => {
            let id = fresh();
            let first = Rc::new(RefCell::new(None));
            let (slot, dynamic, is_known) = (first.clone(), dynamic.clone(), Cell::new(false));
            let shown = RefCell::new(None);
            effect(move || {
                let Some((nodes, scope)) = dynamic.render() else { return };
                // As in the backends: the old children stop before the new ones are built.
                let old = shown.take();
                drop(old);
                let (elements, effects) = Scope::run(|| describe_all(&nodes));
                shown.replace(Some((effects, scope)));
                if is_known.replace(true) {
                    tell(Change::Children(id, elements));
                } else {
                    slot.replace(Some(elements));
                }
            });
            Element::Place(id, first.take().unwrap_or_default())
        }
        other => missing(other.name()),
    }
}

/// The services of the phone, as far as this prototype goes.
struct Phone;

impl Platform for Phone {
    fn push(&self, _: String, _: BuildScreen) {
        missing("push");
    }
    fn pop(&self) {
        missing("pop");
    }
    fn replace(&self, _: String, _: BuildScreen) {
        missing("replace");
    }
    fn pop_to_root(&self) {
        missing("pop_to_root");
    }
    fn sheet(&self, _: u64, _: bool, _: BuildScreen) {
        missing("sheet");
    }
    fn cover(&self, _: u64, _: BuildScreen) {
        missing("cover");
    }
    fn uncover(&self, _: u64) {}
    fn dismiss_sheet(&self, _: u64) {}
    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        let id = fresh();
        state().timers.borrow_mut().insert(id, done);
        tell(Change::Timer { id, milliseconds });
    }
    fn now(&self) -> f64 {
        number(Question::Now)
    }
    fn timestamp(&self) -> f64 {
        number(Question::Timestamp)
    }
    fn locale(&self) -> String {
        text(Question::Locale).unwrap_or_default()
    }
    fn share(&self, _: &str) {
        missing("share");
    }
    fn http(&self, _: Request, _: HttpDone) {
        missing("http");
    }
    fn dialog(&self, _: &Dialog, _: Option<Confirmed>) {
        missing("alert");
    }
    fn storage_get(&self, key: &str) -> Option<String> {
        text(Question::Load(key.into()))
    }
    fn storage_set(&self, key: &str, value: Option<&str>) {
        ask(&Question::Save(key.into(), value.map(str::to_string)));
    }
    fn asset(&self, _: &str) -> String {
        missing("asset")
    }
    fn local_time(&self, _: Option<f64>) -> String {
        missing("dates")
    }
    fn open_url(&self, _: &str) {
        missing("open_url");
    }
    fn clipboard_set(&self, _: &str) {
        missing("copy_to_clipboard");
    }
    fn haptic(&self) {
        missing("haptic");
    }
    fn native_call(&self, call: NativeCall) -> Cancel {
        if call.events {
            missing("events of a module");
        }
        let id = fresh();
        state().calls.borrow_mut().insert(id, call.reply);
        tell(Change::Call {
            id,
            module: call.module.into(),
            swift: call.swift.into(),
            kotlin: call.kotlin.into(),
            js: call.js.into(),
            function: call.function.into(),
            arguments: call.arguments,
        });
        Box::new(move || {
            let _gone = state().calls.borrow_mut().remove(&id);
        })
    }
    fn show_error(&self, message: &str) {
        tell(Change::Error(message.into()));
    }
}

fn number(question: Question) -> f64 {
    let Reply::Number(number) = ask(&question) else { return 0.0 };
    number
}

fn text(question: Question) -> Option<String> {
    let Reply::Text(text) = ask(&question) else { return None };
    text
}

/// What the base has given to a component, in its order.
pub struct Props(Vec<Passed>);

/// A component that the base can mount, by its name.
pub type Component = (&'static str, fn(&Props) -> Node);

impl Props {
    pub fn value<T: DeserializeOwned>(&self, at: usize) -> T {
        match self.0.get(at) {
            Some(Passed::Value(bytes)) => known(bytes),
            _ => panic!("property {at} is no value"),
        }
    }

    /// A signal of the base. Both sides can change it, and both see that.
    #[track_caller]
    pub fn signal<T: Serialize + DeserializeOwned + Clone + 'static>(&self, at: usize) -> Signal<T> {
        let Some(Passed::Signal(id, bytes)) = self.0.get(at) else { panic!("property {at} is no signal") };
        let (id, own) = (*id, signal(known::<T>(bytes)));
        let last = Rc::new(RefCell::new(bytes.clone()));
        let received = last.clone();
        let receive = move |bytes: &[u8]| {
            received.replace(bytes.to_vec());
            own.set(known(bytes));
        };
        state().signals.borrow_mut().insert(id, Rc::new(receive));
        on_cleanup(move || {
            let _gone = state().signals.borrow_mut().remove(&id);
        });
        effect(move || {
            let bytes = protocol::write(&own.get());
            // What has just come from the base does not go back.
            if *last.borrow() != bytes {
                last.replace(bytes.clone());
                tell(Change::Write(id, bytes));
            }
        });
        own
    }

    pub fn callback(&self, at: usize) -> Rc<dyn Fn()> {
        let Some(Passed::Callback(id)) = self.0.get(at) else { panic!("property {at} is no callback") };
        let id = *id;
        Rc::new(move || tell(Change::Invoke(id)))
    }
}

fn known<T: DeserializeOwned>(bytes: &[u8]) -> T {
    protocol::read(bytes).expect("the base passes the type that the package was built for")
}

/// Lets the package take one event, and returns what has changed.
pub fn take(event: Event, components: &[Component]) -> Vec<Change> {
    let state = state();
    match event {
        Event::Mount { id, component, props } => {
            if state.mounted.borrow().is_empty() {
                set_platform(Rc::new(Phone));
            }
            let Some((_, build)) = components.iter().find(|(name, _)| *name == component) else { missing(&component) };
            let (elements, scope) = Scope::run(|| describe_all(&[build(&Props(props))]));
            state.mounted.borrow_mut().insert(id, scope);
            tell(Change::Show(id, elements));
        }
        Event::Unmount(id) => {
            let gone = state.mounted.borrow_mut().remove(&id);
            drop(gone);
        }
        Event::Write(id, bytes) => {
            let receive = state.signals.borrow().get(&id).cloned();
            if let Some(receive) = receive {
                receive(&bytes);
            }
        }
        // No borrow is held while the app's own code runs.
        Event::Click(id) => {
            let run = state.handlers.borrow().get(&id).cloned();
            if let Some(run) = run {
                run();
            }
        }
        Event::Done(id) => {
            let done = state.timers.borrow_mut().remove(&id);
            if let Some(done) = done {
                done();
            }
        }
        Event::Answer(id, answer) => {
            let receive = state.calls.borrow_mut().remove(&id);
            if let Some(receive) = receive {
                receive(&answer);
            }
        }
    }
    uxide::tasks::run_ready();
    state.changes.take()
}

#[cfg(target_arch = "wasm32")]
mod door {
    use std::cell::RefCell;

    #[link(wasm_import_module = "uxide")]
    unsafe extern "C" {
        fn changes(bytes: *const u8, length: usize);
        /// Returns how long the answer is.
        fn ask(bytes: *const u8, length: usize) -> usize;
        fn answer(bytes: *mut u8);
    }

    thread_local! {
        static ROOM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    extern "C" fn uxide_boundary() -> u32 {
        protocol::VERSION
    }

    /// Room for an event, which stays until the next call of this.
    #[unsafe(no_mangle)]
    extern "C" fn uxide_room(length: usize) -> *mut u8 {
        ROOM.with_borrow_mut(|room| {
            *room = vec![0; length];
            room.as_mut_ptr()
        })
    }

    pub fn event() -> protocol::Event {
        let bytes = ROOM.take();
        protocol::read(&bytes).expect("the base has the same version")
    }

    pub fn send(all: &[protocol::Change]) {
        let bytes = protocol::write(&all);
        // SAFETY: the base only reads these bytes, during the call.
        unsafe { changes(bytes.as_ptr(), bytes.len()) }
    }

    pub fn question(question: &protocol::Question) -> protocol::Reply {
        let bytes = protocol::write(question);
        // SAFETY: the base reads these bytes during the first call, and writes into
        // the second one exactly as many as it has said.
        let reply = unsafe {
            let mut reply = vec![0; ask(bytes.as_ptr(), bytes.len())];
            answer(reply.as_mut_ptr());
            reply
        };
        protocol::read(&reply).expect("the base has the same version")
    }
}

#[cfg(target_arch = "wasm32")]
fn ask(question: &Question) -> Reply {
    door::question(question)
}

#[cfg(not(target_arch = "wasm32"))]
fn ask(_: &Question) -> Reply {
    Reply::Nothing
}

#[doc(hidden)]
#[cfg(target_arch = "wasm32")]
pub fn event(components: &[Component]) {
    let changes = take(door::event(), components);
    door::send(&changes);
}

#[doc(hidden)]
#[cfg(not(target_arch = "wasm32"))]
pub fn event(_: &[Component]) {}

/// Makes the crate a package with these components. Stands in for what an attribute
/// on the component would write.
#[macro_export]
macro_rules! patchable {
    ($($name:literal => $build:expr),* $(,)?) => {
        #[unsafe(no_mangle)]
        extern "C" fn uxide_event() {
            $crate::event(&[$(($name, $build)),*]);
        }
    };
}
