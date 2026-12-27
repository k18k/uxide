//! The base's half: runs a package in the interpreter and builds real elements from what
//! it describes. The backend under them does not know that there is a package.

mod door;
mod element;
mod own;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::rc::Rc;

use protocol::{Action, Around, Change, Deed, Element, Event, Linked, Look, Passed, Scalar, ScrollWish, Start};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use uxide::module::{Cancel, NativeCall};
use uxide::view::Node;
use uxide::{
    AppInfo, AppState, Context, Dialog, Dismissed, ElementRef, Focus, Mode, Request, Scope, Scroll, Sheet, Signal,
    Theme, boundary, effect, on_cleanup, signal,
};

use door::Door;
use element::{color, name};
pub use own::{Entry, Given, install, package};

/// Elements that can be replaced, with how often that has happened.
type Place = Signal<(u64, Rc<Vec<Element>>)>;

/// The rows of a `for` with a `key`: their order, and what is in each.
type Rows = (Signal<Vec<u32>>, Rc<RefCell<HashMap<u32, Element>>>);

/// The title and the buttons that a component wants in the title bar.
type Header = Signal<(String, Vec<Action>)>;

/// A place where the package shows something: a component, a screen or a row.
#[derive(Clone)]
struct Root {
    place: Place,
    header: Header,
    /// What to build there again with another version of the package.
    component: Option<(String, Vec<Passed>)>,
}

/// A signal that both sides have: its value as both know it, and what takes a new one
/// from the package.
type Shared = (Rc<RefCell<Vec<u8>>>, Rc<dyn Fn(&[u8])>);

/// A closure of the app, which gets its arguments as bytes.
type Callback = Rc<dyn Fn(Vec<u8>)>;

#[derive(Clone, Copy)]
enum Opened {
    Screen,
    Sheet(Sheet),
    /// Goes away by itself with [`Inner::covers`].
    Cover,
}

struct Inner {
    door: RefCell<Door>,
    waiting: RefCell<VecDeque<Change>>,
    is_applying: Cell<bool>,
    last: Cell<u32>,
    roots: RefCell<HashMap<u32, Root>>,
    values: RefCell<HashMap<u32, Signal<Scalar>>>,
    places: RefCell<HashMap<u32, Place>>,
    rows: RefCell<HashMap<u32, Rows>>,
    signals: RefCell<HashMap<u32, Shared>>,
    callbacks: RefCell<HashMap<u32, Callback>>,
    focuses: RefCell<HashMap<u32, Focus>>,
    scrolls: RefCell<HashMap<u32, Scroll>>,
    calls: RefCell<HashMap<u32, Cancel>>,
    /// Sheets by the number that the package gave them.
    sheets: RefCell<HashMap<u64, Sheet>>,
    /// Screens over everything, by the number that the package gave them. Each is shown
    /// for as long as its scope lives.
    covers: RefCell<HashMap<u64, Scope>>,
    /// The context inside of the last one, for the sheets that it opens.
    in_cover: RefCell<Option<Context>>,
    /// What stands here for the elements that the package names.
    elements: RefCell<HashMap<u64, ElementRef>>,
    /// Screens and sheets of the package, by the place of what is in them.
    opened: RefCell<Vec<(u32, Opened)>>,
    /// What the package knows of the window and the theme.
    around: RefCell<Around>,
    look: RefCell<Look>,
    has_started: Cell<bool>,
    closed: RefCell<Option<String>>,
    errors: RefCell<Vec<String>>,
}

/// A package that runs.
#[derive(Clone)]
pub struct Base(Rc<Inner>);

const STATES: [AppState; 3] = [AppState::Active, AppState::Covered, AppState::Background];
const MODES: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

fn start() -> Start {
    let AppInfo { name, id, version, build, variant } = uxide::app_info();
    Start { languages: boundary::languages(), name, id, version, build, variant }
}

fn around() -> Around {
    let size = uxide::window_size();
    let state = uxide::app_state();
    Around {
        width: size.width,
        height: size.height,
        text_scale: uxide::text_scale(),
        state: STATES.iter().position(|own| *own == state).unwrap_or(0) as u8,
        is_keyboard_visible: uxide::keyboard_visible(),
        mode: uxide::theme_mode() as u8,
        address: uxide::address(),
    }
}

impl Base {
    /// Checks the package and gets it ready. Nothing of the app runs yet.
    pub fn load(package: &[u8]) -> Result<Base, String> {
        Ok(Base(Rc::new(Inner {
            door: RefCell::new(open(package)?),
            waiting: RefCell::default(),
            is_applying: Cell::new(false),
            last: Cell::new(0),
            roots: RefCell::default(),
            values: RefCell::default(),
            places: RefCell::default(),
            rows: RefCell::default(),
            signals: RefCell::default(),
            callbacks: RefCell::default(),
            focuses: RefCell::default(),
            scrolls: RefCell::default(),
            calls: RefCell::default(),
            sheets: RefCell::default(),
            covers: RefCell::default(),
            in_cover: RefCell::default(),
            elements: RefCell::default(),
            opened: RefCell::default(),
            around: RefCell::default(),
            look: RefCell::default(),
            has_started: Cell::new(false),
            closed: RefCell::default(),
            errors: RefCell::default(),
        })))
    }

    /// One component of the package, to stand anywhere among native ones. All that are
    /// mounted share the package's memory, and each has its own state.
    pub fn mount(&self, component: &str, props: Props) -> Node {
        if !self.0.has_started.replace(true) {
            self.send(Event::Start(start()));
        }
        let base = self.clone();
        effect(move || {
            let look = element::look(&uxide::theme());
            if *base.0.look.borrow() != look {
                base.0.look.replace(look.clone());
                base.send(Event::Theme(look));
            }
        });
        let base = self.clone();
        effect(move || {
            let now = around();
            if *base.0.around.borrow() != now {
                base.0.around.replace(now.clone());
                base.send(Event::Around(now));
            }
        });
        let props: Vec<Passed> = props.0.into_iter().map(|pass| pass(self)).collect();
        let component = component.to_string();
        self.root(Some((component.clone(), props.clone())), |id| Event::Mount { id, component, props }).1
    }

    /// A row of a list. The backend gives it another index when it uses it again.
    fn row(&self, builder: u32, index: Signal<usize>) -> Node {
        let number = self.fresh();
        let now = index.get_untracked() as u64;
        let (base, last) = (self.clone(), Cell::new(now));
        let (_, node) = self.root(None, |id| Event::Build { id, builder, row: Some((number, now)) });
        effect(move || {
            let now = index.get() as u64;
            if last.replace(now) != now {
                base.send(Event::Write(number, protocol::write(&now)));
            }
        });
        node
    }

    fn screen(&self, builder: u32, opened: impl FnOnce() -> Opened + 'static) -> Node {
        let row: Linked<u64> = None;
        let (id, node) = self.root(None, |id| Event::Build { id, builder, row });
        let base = self.clone();
        // A handle to a sheet is there when its content has been built.
        uxide::after(0, move || {
            if base.0.roots.borrow().contains_key(&id) {
                base.0.opened.borrow_mut().push((id, opened()));
            }
        });
        node
    }

    /// Asks the package to build something, and shows it for as long as the scope lives.
    fn root(&self, component: Option<(String, Vec<Passed>)>, ask: impl FnOnce(u32) -> Event) -> (u32, Node) {
        let (id, place) = (self.fresh(), signal((0, Rc::default())));
        let header: Header = signal(Default::default());
        self.0.roots.borrow_mut().insert(id, Root { place, header, component });
        let base = self.clone();
        on_cleanup(move || {
            base.0.roots.borrow_mut().remove(&id);
            base.0.opened.borrow_mut().retain(|(own, _)| *own != id);
            base.send(Event::Unmount(id));
        });
        self.send(ask(id));
        self.title_bar(header);
        (id, self.children(place))
    }

    fn title_bar(&self, header: Header) {
        let (base, context) = (self.clone(), uxide::Context::current());
        let shown = RefCell::new(None::<Scope>);
        effect(move || {
            let (title, actions) = header.get();
            drop(shown.take());
            if title.is_empty() && actions.is_empty() {
                return;
            }
            let build = || {
                if !title.is_empty() {
                    uxide::set_title(move || title.clone());
                }
                for Action { icon, label, leading, destructive, on_click } in actions {
                    let base = base.clone();
                    let run = move || base.send(Event::Call(on_click, protocol::Argument::Nothing));
                    let button = uxide::header_action(icon.map(name), label, run);
                    let button = if leading { button.leading() } else { button };
                    if destructive {
                        button.destructive();
                    }
                }
            };
            let ((), scope) = Scope::run(|| context.run(build));
            shown.replace(Some(scope));
        });
    }

    /// Puts another version of the package in the place of this one while the app runs.
    /// Its components stand where they stood and keep what the base has given them. What
    /// they had in signals of their own starts anew, and screens that they had opened
    /// close. A package that does not fit changes nothing.
    pub fn swap(&self, package: &[u8]) -> Result<(), String> {
        let door = open(package)?;
        let opened: Vec<Opened> = self.0.opened.borrow().iter().rev().map(|(_, opened)| *opened).collect();
        for opened in opened {
            match opened {
                Opened::Screen => uxide::pop(),
                Opened::Sheet(sheet) => sheet.dismiss(),
                Opened::Cover => {}
            }
        }
        // First everything of the old one goes, since the new one counts from 1 again.
        self.show_nothing();
        self.0.waiting.borrow_mut().clear();
        self.0.calls.borrow_mut().clear();
        self.0.sheets.borrow_mut().clear();
        self.0.elements.borrow_mut().clear();
        self.uncover_all();
        self.0.door.replace(door);
        self.0.closed.replace(None);
        self.send(Event::Start(start()));
        let look = self.0.look.borrow().clone();
        self.send(Event::Theme(look));
        let now = self.0.around.borrow().clone();
        self.send(Event::Around(now));
        let roots: Vec<(u32, Root)> = self.0.roots.borrow().iter().map(|(id, root)| (*id, root.clone())).collect();
        for (id, root) in roots {
            let Some((component, mut props)) = root.component else { continue };
            for prop in &mut props {
                if let Passed::Signal(id, now) = prop
                    && let Some((last, _)) = self.0.signals.borrow().get(id)
                {
                    *now = last.borrow().clone();
                }
            }
            self.send(Event::Mount { id, component, props });
        }
        Ok(())
    }

    fn show_nothing(&self) {
        let roots: Vec<Root> = self.0.roots.borrow().values().cloned().collect();
        for Root { place, header, .. } in roots {
            // One may have stood in another, and be gone with it.
            if place.is_alive() {
                header.set(Default::default());
                put(place, Vec::new());
            }
        }
    }

    fn uncover_all(&self) {
        // Taken out first, since what ends in them may ask for this list.
        let covers: Vec<Scope> = self.0.covers.borrow_mut().drain().map(|(_, scope)| scope).collect();
        drop(covers);
        self.0.in_cover.replace(None);
    }

    /// The name here for an element that the package names.
    fn named(&self, id: u64) -> ElementRef {
        if let Some(known) = self.0.elements.borrow().get(&id) {
            return *known;
        }
        let own = uxide::element_ref();
        self.keep(|inner| &inner.elements, id, own);
        own
    }

    fn fresh(&self) -> u32 {
        self.0.last.set(self.0.last.get() + 1);
        self.0.last.get()
    }

    /// Keeps something for the package to name, as long as the scope around lives.
    fn keep<K: Eq + Hash + Copy + 'static, T: 'static>(
        &self,
        list: fn(&Inner) -> &RefCell<HashMap<K, T>>,
        id: K,
        value: T,
    ) {
        list(&self.0).borrow_mut().insert(id, value);
        let base = self.clone();
        on_cleanup(move || {
            let _gone = list(&base.0).borrow_mut().remove(&id);
        });
    }

    /// Ties a signal to the one of the package with the same number.
    fn link<T: Serialize + DeserializeOwned + Clone + 'static>(&self, id: u32, own: Signal<T>, now: Vec<u8>) {
        let last = Rc::new(RefCell::new(now));
        let received = last.clone();
        let receive = move |bytes: &[u8]| {
            received.replace(bytes.to_vec());
            if let Ok(value) = protocol::read(bytes)
                && own.is_alive()
            {
                own.set(value);
            }
        };
        let shared: Shared = (last.clone(), Rc::new(receive));
        self.keep(|inner| &inner.signals, id, shared);
        let base = self.clone();
        effect(move || {
            let bytes = protocol::write(&own.get());
            // What has just come from the package does not go back.
            if *last.borrow() != bytes {
                last.replace(bytes.clone());
                base.send(Event::Write(id, bytes));
            }
        });
    }

    /// Why the app has closed, if it has. On a phone the process would end here.
    pub fn closed(&self) -> Option<String> {
        self.0.closed.borrow().clone()
    }

    pub fn errors(&self) -> Vec<String> {
        self.0.errors.borrow().clone()
    }

    /// The names of the package's components.
    pub fn components(&self) -> Vec<String> {
        self.0.door.borrow().shapes.has.iter().map(|(name, _)| name.clone()).collect()
    }

    /// How many bytes of memory the package has. It never gives any back.
    pub fn memory(&self) -> usize {
        self.0.door.borrow().memory()
    }

    /// How many things the base keeps for the package.
    pub fn kept(&self) -> usize {
        let own = &self.0;
        let things = [
            own.roots.borrow().len(),
            own.values.borrow().len(),
            own.places.borrow().len(),
            own.rows.borrow().len(),
            own.signals.borrow().len(),
            own.callbacks.borrow().len(),
            own.focuses.borrow().len(),
            own.scrolls.borrow().len(),
            own.calls.borrow().len(),
            own.sheets.borrow().len(),
            own.covers.borrow().len(),
            own.elements.borrow().len(),
            own.opened.borrow().len(),
        ];
        things.iter().sum()
    }

    pub(crate) fn send(&self, event: Event) {
        if self.0.closed.borrow().is_some() {
            return;
        }
        let outcome = self.0.door.borrow_mut().send(&event);
        match outcome {
            Ok(changes) => {
                for change in changes {
                    match change {
                        // The backend is waiting for it: a row needs its height at once.
                        Change::Show(id, elements) => self.show(id, elements),
                        change => self.0.waiting.borrow_mut().push_back(change),
                    }
                }
                self.apply();
            }
            Err(message) => {
                // What it wanted to change on the screen never leaves its memory.
                self.0.closed.replace(Some(message));
                self.show_nothing();
            }
        }
    }

    fn show(&self, id: u32, elements: Vec<Element>) {
        let place = self.0.roots.borrow().get(&id).map(|root| root.place);
        if let Some(place) = place {
            put(place, elements);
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

    /// An earlier change may have taken a component away, and with it what a later one
    /// is about. Such a change has nothing to do any more.
    fn change(&self, change: Change) {
        let platform = boundary::platform();
        let base = self.clone();
        match change {
            Change::Show(id, elements) => self.show(id, elements),
            Change::Set(id, value) => {
                let own = self.0.values.borrow().get(&id).copied();
                if let Some(own) = own {
                    own.set(value);
                }
            }
            Change::Children(id, elements) => {
                let place = self.0.places.borrow().get(&id).copied();
                if let Some(place) = place {
                    put(place, elements);
                }
            }
            Change::Rows(id, rows) => {
                let own = self.0.rows.borrow().get(&id).cloned();
                if let Some((order, known)) = own {
                    let now: Vec<u32> = rows.iter().map(|(id, _)| *id).collect();
                    known.borrow_mut().retain(|id, _| now.contains(id));
                    let new = rows.into_iter().filter_map(|(id, element)| Some((id, element?)));
                    known.borrow_mut().extend(new);
                    order.set(now);
                }
            }
            Change::Write(id, bytes) => {
                let receive = self.0.signals.borrow().get(&id).map(|(_, receive)| receive.clone());
                if let Some(receive) = receive {
                    receive(&bytes);
                }
            }
            Change::Invoke(id, arguments) => {
                let run = self.0.callbacks.borrow().get(&id).cloned();
                if let Some(run) = run {
                    run(arguments);
                }
            }
            Change::Focus(id, take) => {
                let focus = self.0.focuses.borrow().get(&id).copied();
                if let Some(focus) = focus {
                    if take { focus.take() } else { focus.release() }
                }
            }
            Change::Scroll(id, wish) => {
                let scroll = self.0.scrolls.borrow().get(&id).copied();
                if let Some(scroll) = scroll {
                    match wish {
                        ScrollWish::Start => scroll.to_start(),
                        ScrollWish::End => scroll.to_end(),
                        ScrollWish::Offset(points) => scroll.to(points),
                        ScrollWish::Row(row) => scroll.to_row(row as usize),
                    }
                }
            }
            Change::Header(id, title, actions) => {
                let header = self.0.roots.borrow().get(&id).map(|root| root.header);
                if let Some(header) = header {
                    header.set((title, actions));
                }
            }
            Change::Push { title, builder, replaces } => {
                let build = move || base.screen(builder, || Opened::Screen);
                if replaces { uxide::replace(title, build) } else { uxide::push(title, build) }
            }
            Change::Cover { id, builder } => {
                let show = move || {
                    let content = move || {
                        base.0.in_cover.replace(Some(Context::current()));
                        base.screen(builder, || Opened::Cover)
                    };
                    uxide::cover(true, content);
                };
                let ((), scope) = Scope::run(show);
                self.0.covers.borrow_mut().insert(id, scope);
            }
            Change::Uncover(id) => {
                let gone = self.0.covers.borrow_mut().remove(&id);
                drop(gone);
            }
            Change::Sheet { id, builder, over_cover } => {
                let own = Rc::new(Cell::new(None));
                let (handle, content) = (own.clone(), base.clone());
                let open = move || {
                    Sheet::open(move || {
                        content.screen(builder, move || handle.get().map_or(Opened::Screen, Opened::Sheet))
                    })
                };
                let context = self.0.in_cover.borrow().clone().filter(|_| over_cover);
                let sheet = match context {
                    Some(context) => context.run(open),
                    None => open(),
                };
                own.set(Some(sheet));
                self.0.sheets.borrow_mut().insert(id, sheet);
                sheet.on_dismiss(move |by| {
                    base.0.sheets.borrow_mut().remove(&id);
                    if by == Dismissed::ByUser {
                        base.send(Event::SheetClosed(id));
                    }
                });
            }
            Change::Ask(protocol::Question { title, message, action, cancel, destructive, agreed }) => {
                let mut dialog = Dialog::new(title).message(message);
                if let Some(action) = action {
                    dialog = dialog.action(action);
                }
                if let Some(cancel) = cancel {
                    dialog = dialog.cancel(cancel);
                }
                if destructive {
                    dialog = dialog.destructive();
                }
                match agreed {
                    Some(id) => dialog.ask(move || base.send(Event::Done(id))),
                    None => dialog.show(),
                }
            }
            Change::Do(deed) => match deed {
                Deed::Pop => platform.pop(),
                Deed::PopToRoot => platform.pop_to_root(),
                Deed::HoldSheet(id, held) => {
                    let sheet = self.0.sheets.borrow().get(&id).copied();
                    if let Some(sheet) = sheet {
                        sheet.modal(held);
                    }
                }
                Deed::DismissSheet(id) => {
                    let sheet = self.0.sheets.borrow().get(&id).copied();
                    if let Some(sheet) = sheet {
                        sheet.dismiss();
                    }
                }
                Deed::Share(text) => platform.share(&text),
                Deed::OpenUrl(url) => platform.open_url(&url),
                Deed::Copy(text) => platform.clipboard_set(&text),
                Deed::Haptic => platform.haptic(),
                Deed::HideKeyboard => platform.hide_keyboard(),
                Deed::ForgetPictures => platform.forget_pictures(),
                Deed::OpenSettings => platform.open_app_settings(),
                Deed::Go(address) => {
                    uxide::router::open_address(&address);
                }
            },
            Change::Timer { id, milliseconds } => uxide::after(milliseconds, move || base.send(Event::Done(id))),
            Change::Frame(id) => platform.frame(Box::new(move |time| base.send(Event::Frame(id, time)))),
            Change::Http { id, method, url, headers, body } => {
                Request { method, url, headers, body }.send(move |response| {
                    let response = response.map(|uxide::Response { status, body, headers }| protocol::Response {
                        status,
                        headers,
                        body,
                    });
                    base.send(Event::Response(id, response));
                });
            }
            Change::Call { id, module, swift, kotlin, js, function, arguments, events } => {
                let arguments = self.with_own_elements(arguments);
                let cancel = platform.native_call(NativeCall {
                    module: name(module),
                    swift: name(swift),
                    kotlin: name(kotlin),
                    js: name(js),
                    function: name(function),
                    arguments,
                    events,
                    reply: Rc::new(move |answer| base.send(Event::Answer(id, answer.to_string()))),
                });
                // One answer ends a call by itself.
                if events {
                    self.0.calls.borrow_mut().insert(id, cancel);
                }
            }
            Change::Cancel(id) => {
                let cancel = self.0.calls.borrow_mut().remove(&id);
                if let Some(cancel) = cancel {
                    cancel();
                }
            }
            Change::Theme(look) => {
                // Known already, so it does not go back.
                self.0.look.replace(look.clone());
                let (tints, font) = look;
                let mut theme = Theme::new();
                for (hue, light, dark, light_alpha, dark_alpha) in tints {
                    theme = match color(&hue) {
                        uxide::Color::Custom(name) => theme.custom_alpha(name, light, light_alpha, dark, dark_alpha),
                        role => theme.color(role, light, dark),
                    };
                }
                uxide::set_theme(if let Some(font) = font { theme.font(font) } else { theme });
            }
            Change::Mode(mode) => {
                // Known already, so it does not go back.
                self.0.around.borrow_mut().mode = mode;
                uxide::set_theme_mode(MODES[usize::from(mode).min(2)]);
            }
            Change::Error(message) => {
                platform.show_error(&message);
                self.0.errors.borrow_mut().push(message);
            }
        }
    }

    /// The arguments of a call, with the names here for the elements in them.
    fn with_own_elements(&self, arguments: String) -> String {
        fn rename(base: &Base, value: &mut Value) {
            match value {
                Value::Object(fields) => match fields.get("$element").and_then(Value::as_u64) {
                    // One that is gone has no view either way.
                    Some(id) => {
                        let own = base.0.elements.borrow().get(&id).map_or(0, |own| own.id());
                        fields.insert("$element".into(), own.into());
                    }
                    None => fields.values_mut().for_each(|value| rename(base, value)),
                },
                Value::Array(all) => all.iter_mut().for_each(|value| rename(base, value)),
                _ => {}
            }
        }
        if !arguments.contains("$element") {
            return arguments;
        }
        let Ok(mut value) = serde_json::from_str::<Value>(&arguments) else { return arguments };
        rename(self, &mut value);
        value.to_string()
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
}

fn open(package: &[u8]) -> Result<Door, String> {
    let door = Door::open(package)?;
    own::check(&door.shapes)?;
    Ok(door)
}

fn put(place: Place, elements: Vec<Element>) {
    place.update(|(times, old)| {
        *times += 1;
        *old = Rc::new(elements);
    });
}

type Pass = Box<dyn FnOnce(&Base) -> Passed>;

/// What a native component gives to one of a package, in the order that it expects.
#[derive(Default)]
pub struct Props(Vec<Pass>);

impl Props {
    pub fn value(mut self, value: &impl Serialize) -> Self {
        let bytes = protocol::write(value);
        self.0.push(Box::new(move |_| Passed::Value(bytes)));
        self
    }

    /// Both sides can change it, and both see that.
    pub fn signal<T: Serialize + DeserializeOwned + Clone + 'static>(mut self, own: Signal<T>) -> Self {
        self.0.push(Box::new(move |base| {
            let (id, now) = (base.fresh(), protocol::write(&own.get_untracked()));
            base.link(id, own, now.clone());
            Passed::Signal(id, now)
        }));
        self
    }

    /// A closure. It gets its arguments as bytes.
    pub fn given(mut self, run: impl Fn(Vec<u8>) + 'static) -> Self {
        self.0.push(Box::new(move |base| {
            let id = base.fresh();
            let run: Callback = Rc::new(run);
            base.keep(|inner| &inner.callbacks, id, run);
            Passed::Callback(id)
        }));
        self
    }
}
