//! The package's half: takes the elements of an app apart into data, and hands the
//! answers and taps of the base to the closures that wait for them.

mod describe;
mod phone;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use protocol::{Action, Argument, Around, Change, Event, Hue, Passed, Reply, Wanted};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uxide::view::{Color, Node};
use uxide::{
    AppState, BuildScreen, Confirmed, Header, HttpDone, Mode, Scope, Signal, boundary, effect, on_cleanup, signal,
};

use describe::describe_all;

type OnFrame = Box<dyn FnOnce(f64)>;
type Handler = Rc<dyn Fn(Argument)>;
type Receive = Rc<dyn Fn(&str)>;
type Write = Rc<dyn Fn(&[u8])>;

enum Builder {
    Screen(BuildScreen),
    Row(Rc<dyn Fn(Signal<usize>) -> Node>),
}

#[derive(Default)]
struct State {
    has_started: Cell<bool>,
    last: Cell<u32>,
    changes: RefCell<Vec<Change>>,
    handlers: RefCell<HashMap<u32, Handler>>,
    builders: RefCell<HashMap<u32, Builder>>,
    timers: RefCell<HashMap<u32, Confirmed>>,
    frames: RefCell<HashMap<u32, OnFrame>>,
    requests: RefCell<HashMap<u32, HttpDone>>,
    /// Calls of modules, and whether more than one answer comes.
    calls: RefCell<HashMap<u32, (Receive, bool)>>,
    shown: RefCell<HashMap<u32, Scope>>,
    /// What takes a new value of a signal that the base has too.
    signals: RefCell<HashMap<u32, Write>>,
    /// The appearance that both sides know.
    mode: Cell<u8>,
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
    protocol::OF_THE_PACKAGE | state.last.get()
}

fn tell(change: Change) {
    state().changes.borrow_mut().push(change);
}

/// Never silent: a part of the app that does not show would be worse than none.
fn missing(what: &str) -> ! {
    panic!("`{what}` cannot cross the boundary yet")
}

/// Keeps a value for the base to ask for, as long as the scope around lives.
fn keep<T: 'static>(list: fn(&State) -> &RefCell<HashMap<u32, T>>, id: u32, value: T) {
    list(&state()).borrow_mut().insert(id, value);
    on_cleanup(move || {
        // Dropped after the borrow, since it may have a cleanup of its own.
        let _gone = STATE.try_with(|state| list(state).borrow_mut().remove(&id));
    });
}

fn listen(run: impl Fn(Argument) + 'static) -> u32 {
    let id = fresh();
    let run: Handler = Rc::new(run);
    keep(|state| &state.handlers, id, run);
    id
}

/// Ties a signal to the one of the base with the same number.
fn link<T: Serialize + DeserializeOwned + Clone + 'static>(id: u32, own: Signal<T>, now: Vec<u8>) {
    let last = Rc::new(RefCell::new(now));
    let received = last.clone();
    let receive = move |bytes: &[u8]| {
        received.replace(bytes.to_vec());
        if own.is_alive() {
            own.set(known(bytes));
        }
    };
    let receive: Write = Rc::new(receive);
    keep(|state| &state.signals, id, receive);
    effect(move || {
        let bytes = protocol::write(&own.get());
        // What has just come from the base does not go back.
        if *last.borrow() != bytes {
            last.replace(bytes.clone());
            tell(Change::Write(id, bytes));
        }
    });
}

fn known<T: DeserializeOwned>(bytes: &[u8]) -> T {
    protocol::read(bytes).expect("the base passes the type that the package was built for")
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
        let own = signal(known::<T>(bytes));
        link(*id, own, bytes.clone());
        own
    }

    pub fn callback(&self, at: usize) -> Rc<dyn Fn()> {
        let Some(Passed::Callback(id)) = self.0.get(at) else { panic!("property {at} is no callback") };
        let id = *id;
        Rc::new(move || tell(Change::Invoke(id)))
    }
}

/// Builds what stands in a place of the base, and tells it.
fn show(id: u32, build: impl FnOnce() -> Node) {
    let (elements, scope) = Scope::run(|| describe_all(&[build()]));
    state().shown.borrow_mut().insert(id, scope);
    tell(Change::Show(id, elements));
}

/// The same for something that can have a title bar.
fn show_screen(id: u32, build: BuildScreen) {
    show(id, || {
        let (header, node) = Header::build(String::new(), build);
        let shown = RefCell::new(None::<Scope>);
        let told = Cell::new(false);
        effect(move || {
            let (title, actions) = (header.title(), header.actions());
            drop(shown.take());
            let (actions, scope) = Scope::run(|| {
                let action = |action: &uxide::HeaderAction| {
                    let run = action.on_click.clone();
                    Action {
                        icon: action.icon.map(str::to_string),
                        label: action.label.clone(),
                        leading: action.leading,
                        destructive: action.destructive,
                        on_click: listen(move |_| run()),
                    }
                };
                actions.iter().map(action).collect::<Vec<_>>()
            });
            shown.replace(Some(scope));
            // Most have none, and a component in the middle of a screen must not take
            // away the title of that.
            if told.get() || !title.is_empty() || !actions.is_empty() {
                told.set(true);
                tell(Change::Header(id, title, actions));
            }
        });
        node
    });
}

const STATES: [AppState; 3] = [AppState::Active, AppState::Covered, AppState::Background];
const MODES: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

/// Effects that live as long as the package.
fn start() {
    if state().has_started.replace(true) {
        return;
    }
    uxide::set_platform(Rc::new(phone::Phone));
    let is_known = Cell::new(false);
    effect(move || {
        let theme = uxide::theme();
        // The base has its own until the package chooses one.
        if !is_known.replace(true) {
            return;
        }
        let hex = |(red, green, blue): uxide::Rgb| u32::from_be_bytes([0, red, green, blue]);
        let tint = |(color, light, dark): (Color, uxide::Rgb, uxide::Rgb)| {
            let (light_alpha, dark_alpha) = theme.alphas_of(color);
            (describe::hue(color), hex(light), hex(dark), light_alpha, dark_alpha)
        };
        let mut tints: Vec<(Hue, u32, u32, f64, f64)> = theme.all_colors().map(tint).collect();
        tints.sort_by_key(|(hue, ..)| format!("{hue:?}"));
        tell(Change::Theme(tints, theme.font_family().map(str::to_string)));
    });
    effect(|| {
        let mode = uxide::theme_mode() as u8;
        if state().mode.replace(mode) != mode {
            tell(Change::Mode(mode));
        }
    });
}

/// Lets the package take one event, and returns what has changed.
pub fn take(event: Event, components: &[Component]) -> Vec<Change> {
    start();
    let state = state();
    // No borrow is held while the app's own code runs.
    match event {
        Event::Around(around) => {
            let Around { width, height, text_scale, state: now, is_keyboard_visible, mode } = around;
            uxide::set_window_size(width, height);
            uxide::set_text_scale(text_scale);
            uxide::set_app_state(STATES[usize::from(now)]);
            uxide::set_keyboard_visible(is_keyboard_visible);
            if state.mode.replace(mode) != mode {
                uxide::set_theme_mode(MODES[usize::from(mode)]);
            }
        }
        Event::Mount { id, component, props } => {
            let Some((_, build)) = components.iter().find(|(name, _)| *name == component) else { missing(&component) };
            let build = *build;
            show_screen(
                id,
                Box::new(move || {
                    boundary::begin_screen();
                    build(&Props(props))
                }),
            );
        }
        Event::Build { id, builder, row } => {
            let row_builder = match state.builders.borrow().get(&builder) {
                Some(Builder::Row(build)) => Some(build.clone()),
                _ => None,
            };
            if let (Some(build), Some((number, index))) = (row_builder, row) {
                show(id, move || {
                    let own = signal(index as usize);
                    let receive = move |bytes: &[u8]| own.set(known::<u64>(bytes) as usize);
                    let receive: Write = Rc::new(receive);
                    keep(|state| &state.signals, number, receive);
                    build(own)
                });
            } else {
                let screen = state.builders.borrow_mut().remove(&builder);
                if let Some(Builder::Screen(build)) = screen {
                    show_screen(id, build);
                }
            }
        }
        Event::Unmount(id) => {
            let gone = state.shown.borrow_mut().remove(&id);
            drop(gone);
        }
        Event::Write(id, bytes) => {
            let receive = state.signals.borrow().get(&id).cloned();
            if let Some(receive) = receive {
                receive(&bytes);
            }
        }
        Event::Call(id, argument) => {
            let run = state.handlers.borrow().get(&id).cloned();
            if let Some(run) = run {
                run(argument);
            }
        }
        Event::Done(id) => {
            let done = state.timers.borrow_mut().remove(&id);
            if let Some(done) = done {
                done();
            }
        }
        Event::Frame(id, time) => {
            let done = state.frames.borrow_mut().remove(&id);
            if let Some(done) = done {
                done(time);
            }
        }
        Event::Answer(id, answer) => {
            let known = state.calls.borrow().get(&id).cloned();
            if let Some((receive, has_more)) = known {
                if !has_more {
                    state.calls.borrow_mut().remove(&id);
                }
                receive(&answer);
            }
        }
        Event::Response(id, response) => {
            let done = state.requests.borrow_mut().remove(&id);
            if let Some(done) = done {
                done(response.map(|protocol::Response { status, headers, body }| uxide::Response {
                    status,
                    body,
                    headers,
                }));
            }
        }
        Event::SheetClosed(id) => {
            boundary::close_by_user(id);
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

    pub fn question(question: &protocol::Wanted) -> protocol::Reply {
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
fn ask(question: &Wanted) -> Reply {
    door::question(question)
}

#[cfg(not(target_arch = "wasm32"))]
fn ask(_: &Wanted) -> Reply {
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
        // Two packages compiled into one app would both have it.
        #[cfg_attr(target_family = "wasm", unsafe(no_mangle))]
        #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
        extern "C" fn uxide_event() {
            $crate::event(&[$(($name, $build)),*]);
        }
    };
}
