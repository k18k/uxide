//! The package's half: takes the elements of an app apart into data, and hands the
//! answers and taps of the base to the closures that wait for them.

mod describe;
mod phone;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::patches::inside;
use crate::patches::inside::News;
use crate::patches::protocol::{
    Action, Argument, Around, Change, Deed, Event, Hue, Look, Passed, Reply, Start, Wanted,
};
use crate::view::{Color, IntoView, Native, Node};
use crate::{AppState, BuildScreen, Confirmed, Header, HttpDone, Mode, Scope, Signal, effect, on_cleanup, signal};
use serde::Serialize;
use serde::de::DeserializeOwned;

use describe::describe_all;
pub(crate) use phone::measure_text;

type OnFrame = Box<dyn FnOnce(f64)>;
type Handler = Rc<dyn Fn(Argument)>;
type Receive = Rc<dyn Fn(&str)>;
type Write = Rc<dyn Fn(&[u8])>;

/// A native component by its name, and what gives each of its properties as it is now.
type Own = Rc<(String, Vec<Box<dyn Fn() -> Passed>>)>;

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
    /// Native components that are built and not described yet.
    owns: RefCell<HashMap<u32, Own>>,
    /// What takes a new value of a signal that the base has too.
    signals: RefCell<HashMap<u32, Write>>,
    /// The appearance and the theme that both sides know.
    mode: Cell<u8>,
    look: RefCell<Option<Look>>,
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
    crate::patches::protocol::OF_THE_PACKAGE | state.last.get()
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
        let bytes = crate::patches::protocol::write(&own.get());
        // What has just come from the base does not go back.
        if *last.borrow() != bytes {
            last.replace(bytes.clone());
            tell(Change::Write(id, bytes));
        }
    });
}

fn known<T: DeserializeOwned>(bytes: &[u8]) -> T {
    crate::patches::protocol::read(bytes).expect("the base passes the type that the package was built for")
}

/// What the base has given to a component, in its order.
pub struct Props(Vec<Passed>);

/// Builds a component from what the base has given to it.
pub type Component = fn(&Props) -> Node;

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

    /// A closure of the base. It gets the arguments as bytes.
    pub fn invoke(&self, at: usize) -> impl Fn(Vec<u8>) + use<> {
        let Some(Passed::Callback(id)) = self.0.get(at) else { panic!("property {at} is no callback") };
        let id = *id;
        move |arguments| tell(Change::Invoke(id, arguments))
    }
}

/// What a component of the package gives to one of the native part.
#[derive(Default)]
pub struct Gift(Vec<Box<dyn Fn() -> Passed>>);

impl Gift {
    pub fn value(mut self, value: &impl Serialize) -> Self {
        let bytes = crate::patches::protocol::write(value);
        self.0.push(Box::new(move || Passed::Value(bytes.clone())));
        self
    }

    /// Both sides can change it, and both see that.
    pub fn signal<T: Serialize + DeserializeOwned + Clone + 'static>(mut self, own: Signal<T>) -> Self {
        let (id, now) = (fresh(), crate::patches::protocol::write(&own.get_untracked()));
        link(id, own, now);
        // It may change before the base hears of the component.
        self.0.push(Box::new(move || Passed::Signal(id, crate::patches::protocol::write(&own.get_untracked()))));
        self
    }

    pub fn given(mut self, run: impl Fn(Vec<u8>) + 'static) -> Self {
        let id = listen(move |argument| {
            if let Argument::Given(bytes) = argument {
                run(bytes);
            }
        });
        self.0.push(Box::new(move || Passed::Callback(id)));
        self
    }

    /// An element that stands for the component until it is described.
    pub fn node(self, name: &str) -> Node {
        let id = fresh();
        let own: Own = Rc::new((name.to_string(), self.0));
        keep(|state| &state.owns, id, own);
        Native::new(format!("{OWN}{id}")).into_view()
    }
}

/// No name of an element begins like this.
const OWN: &str = "\0own ";

/// The native component that an element stands for.
fn own_of(name: &str) -> Option<(String, Vec<Passed>)> {
    let id = name.strip_prefix(OWN)?.parse().ok()?;
    let own = state().owns.borrow().get(&id).cloned()?;
    Some((own.0.clone(), own.1.iter().map(|now| now()).collect()))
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
        let told = Cell::new(false);
        follow_header(header, move |title, actions| {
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

/// Runs now and after each change of a title bar.
fn follow_header(header: Header, run: impl Fn(String, Vec<Action>) + 'static) {
    let shown = RefCell::new(None::<Scope>);
    effect(move || {
        let (title, actions) = (header.title(), header.actions());
        drop(shown.take());
        let (actions, scope) = Scope::run(|| {
            let action = |action: &crate::HeaderAction| {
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
        run(title, actions);
    });
}

const STATES: [AppState; 3] = [AppState::Active, AppState::Covered, AppState::Background];
const MODES: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

/// Effects that live as long as the package.
fn start() {
    if state().has_started.replace(true) {
        return;
    }
    crate::set_platform(Rc::new(phone::Phone));
    inside::screens_are(inside::Elsewhere {
        open: |address| tell(Change::Do(Deed::Go(address.into()))),
        is_on_top: |screen| match ask(&Wanted::OnTop(screen as u32)) {
            Reply::Number(number) => number != 0.0,
            _ => true,
        },
        wants_returns: |screen| tell(Change::Returns(screen as u32)),
        wants_visits: || tell(Change::Visits),
        is_at: |address, route| tell(Change::At(address.into(), route.into())),
        fresh: || u64::from(fresh()),
    });
    inside::on_news(|news| tell(Change::News(news.write())));
    let is_known = Cell::new(false);
    effect(move || {
        let theme = crate::theme();
        // The base has its own until the package chooses one.
        if !is_known.replace(true) {
            return;
        }
        let hex = |(red, green, blue): crate::Rgb| u32::from_be_bytes([0, red, green, blue]);
        let tint = |(color, light, dark): (Color, crate::Rgb, crate::Rgb)| {
            let (light_alpha, dark_alpha) = theme.alphas_of(color);
            (describe::hue(color), hex(light), hex(dark), light_alpha, dark_alpha)
        };
        let mut tints: Vec<(Hue, u32, u32, f64, f64)> = theme.all_colors().map(tint).collect();
        tints.sort_by_key(|(hue, ..)| format!("{hue:?}"));
        let look: Look = (tints, theme.font_family().map(str::to_string));
        if state().look.replace(Some(look.clone())).as_ref() != Some(&look) {
            tell(Change::Theme(look));
        }
    });
    effect(|| {
        let mode = crate::theme_mode() as u8;
        if state().mode.replace(mode) != mode {
            tell(Change::Mode(mode));
        }
    });
}

/// Lets the package take one event, and returns what has changed.
pub fn take(event: Event, component: Option<Component>) -> Vec<Change> {
    start();
    let state = state();
    // No borrow is held while the app's own code runs.
    match event {
        Event::Start(Start { platform, place, news, name, id, version, build, variant, state }) => {
            crate::set_app(&name, &id, &version, build, variant.as_deref().unwrap_or_default());
            crate::release::runs_on(&platform);
            inside::count_from(place.saturating_mul(1 << 20));
            news.iter().filter_map(|news| News::read(news)).for_each(News::hear);
            if let Some(state) = state {
                crate::hot::resume(&state);
            }
        }
        Event::Theme(look) => {
            state.look.replace(Some(look.clone()));
            let (tints, font) = look;
            let mut theme = crate::Theme::new();
            for (hue, light, dark, light_alpha, dark_alpha) in tints {
                theme = match describe::color(hue) {
                    Color::Custom(name) => theme.custom_alpha(name, light, light_alpha, dark, dark_alpha),
                    role => theme.color(role, light, dark),
                };
            }
            crate::set_theme(if let Some(font) = font { theme.font(font) } else { theme });
        }
        Event::Around(around) => {
            let Around { width, height, text_scale, state: now, is_keyboard_visible, mode, address } = around;
            inside::is_at(&address);
            crate::set_window_size(width, height);
            crate::set_text_scale(text_scale);
            crate::set_app_state(STATES[usize::from(now)]);
            crate::set_keyboard_visible(is_keyboard_visible);
            if state.mode.replace(mode) != mode {
                crate::set_theme_mode(MODES[usize::from(mode)]);
            }
        }
        Event::Mount { id, component: name, props } => {
            let Some(build) = component else { missing(&name) };
            show_screen(
                id,
                Box::new(move || {
                    inside::begin_screen();
                    inside::in_place(u64::from(id), || build(&Props(props)))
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
                    inside::next_is(u64::from(id));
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
                done(response.map(|crate::patches::protocol::Response { status, headers, body }| crate::Response {
                    status,
                    body,
                    headers,
                }));
            }
        }
        Event::SheetClosed(id) => {
            inside::close_by_user(id);
        }
        Event::News(news) => {
            if let Some(news) = News::read(&news) {
                news.hear();
            }
        }
        Event::Returned(screen) => inside::returned(u64::from(screen)),
        Event::Visited { address, route, title, is_sheet, is_return } => {
            // As many as the app has routes.
            inside::visited(address, route.leak(), title, is_sheet, is_return);
        }
        Event::Open(address) => {
            tell(Change::Opening);
            let opened = crate::router::open_here(&address);
            tell(Change::Opened(opened));
        }
        Event::Save => {
            // Released code may have other types behind the same names.
            if cfg!(debug_assertions) {
                tell(Change::Saved(crate::hot::save()));
            }
        }
        Event::Resumed => {
            crate::hot::end();
        }
    }
    crate::tasks::run_ready();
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
        crate::patches::protocol::VERSION
    }

    /// Room for an event, which stays until the next call of this.
    #[unsafe(no_mangle)]
    extern "C" fn uxide_room(length: usize) -> *mut u8 {
        ROOM.with_borrow_mut(|room| {
            *room = vec![0; length];
            room.as_mut_ptr()
        })
    }

    pub fn event() -> crate::patches::protocol::Event {
        let bytes = ROOM.take();
        crate::patches::protocol::read(&bytes).expect("the base has the same version")
    }

    pub fn send(all: &[crate::patches::protocol::Change]) {
        bytes(&crate::patches::protocol::write(&all));
    }

    pub fn bytes(bytes: &[u8]) {
        // SAFETY: the base only reads these bytes, during the call.
        unsafe { changes(bytes.as_ptr(), bytes.len()) }
    }

    pub fn question(question: &crate::patches::protocol::Wanted) -> crate::patches::protocol::Reply {
        let bytes = crate::patches::protocol::write(question);
        // SAFETY: the base reads these bytes during the first call, and writes into
        // the second one exactly as many as it has said.
        let reply = unsafe {
            let mut reply = vec![0; ask(bytes.as_ptr(), bytes.len())];
            answer(reply.as_mut_ptr());
            reply
        };
        crate::patches::protocol::read(&reply).expect("the base has the same version")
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

/// The whole app, after its `main` has run.
#[doc(hidden)]
#[cfg(target_arch = "wasm32")]
pub fn launched() -> Node {
    let root = crate::take_launched().expect("`#[uxide::main]` calls `uxide::launch`");
    root()
}

/// Every event but the first one for a component.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
extern "C" fn uxide_event() {
    door::send(&take(door::event(), None));
}

/// Builds a component for the base, which calls the function of that component.
#[doc(hidden)]
#[cfg(target_arch = "wasm32")]
pub fn mount(component: Component) {
    door::send(&take(door::event(), Some(component)));
}

#[doc(hidden)]
#[cfg(target_arch = "wasm32")]
pub fn tell_shape(shape: &str) {
    door::bytes(shape.as_bytes());
}
