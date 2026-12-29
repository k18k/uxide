//! The base's half: runs a package in the interpreter and builds real elements from what
//! it describes. The backend under them does not know that there is a package.

mod door;
mod element;
mod fetch;
mod keeper;
mod merge;
mod own;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use crate::module::{Cancel, NativeCall};
use crate::patches::inside;
use crate::patches::inside::{Here, News};
use crate::patches::protocol::{
    Action, Around, Change, Deed, Element, Event, Linked, Look, Passed, Scalar, ScrollWish, Start,
};
use crate::release::platform_name;
use crate::router::of_package;
use crate::view::Node;
use crate::{
    AppInfo, AppState, Context, Dialog, Dismissed, ElementRef, Focus, Mode, Request, Scope, Scroll, Sheet, Signal,
    Theme, effect, on_cleanup, signal,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use door::Door;
use element::{color, name};
pub use keeper::{Carried, carry, keep_in, package, renew_all};
pub use own::{Entry, Given, describe, install};

/// Elements that can be replaced, with how often that has happened.
#[derive(Clone)]
struct Place {
    now: Signal<(u64, Rc<Vec<Element>>)>,
    /// Which of them the backend has built. It may take its time, such as for a tab that
    /// nobody has opened.
    built: Rc<Cell<Option<u64>>>,
}

impl Place {
    fn new(elements: Vec<Element>) -> Place {
        Place { now: signal((0, Rc::new(elements))), built: Rc::default() }
    }

    fn is_built(&self) -> bool {
        !self.now.is_alive() || self.built.get() == Some(self.now.with_untracked(|(times, _)| *times))
    }

    fn put(&self, elements: Vec<Element>) {
        self.now.update(|(times, old)| {
            *times += 1;
            *old = Rc::new(elements);
        });
    }
}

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
    /// What code of the app would find in this place.
    context: Context,
    here: Rc<Here>,
    /// Whether the package wants to hear when the user comes back here.
    wants_returns: Rc<Cell<bool>>,
}

/// A stack or a tab of the package: a place that screens open from, like a [`Root`].
struct Stand {
    context: Context,
    here: Rc<Here>,
    wants_returns: Rc<Cell<bool>>,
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

/// The version of this Uxide, for a message when another one does not fit.
pub const UXIDE: &str = env!("CARGO_PKG_VERSION");

/// The name of the component that is the whole app; see `uxide run --preview`.
pub const WHOLE: &str = "__app";

/// What an app that is looked at in another one would know by itself.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Preview {
    pub name: String,
    pub id: String,
    pub version: String,
    pub build: u32,
    #[serde(default)]
    pub variant: Option<String>,
    /// The address of the folder `assets`, with a `/` at its end.
    pub assets: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

/// Which version of which package this is.
pub struct Version {
    package: String,
    /// When the patch was made; `None` for what the app was built with.
    made: Option<u64>,
    has_worked: Cell<bool>,
}

struct Inner {
    /// Nothing for one that a test has loaded by itself.
    version: RefCell<Option<Version>>,
    door: RefCell<Door>,
    waiting: RefCell<VecDeque<Change>>,
    is_applying: Cell<bool>,
    last: Cell<u32>,
    roots: RefCell<HashMap<u32, Root>>,
    stands: RefCell<HashMap<u32, Stand>>,
    /// Stands that have asked for [`Event::Returned`] before they were built.
    early: RefCell<HashSet<u32>>,
    /// The title bars of stacks.
    titled: RefCell<HashMap<u32, Header>>,
    /// The number of its routes, if the package has those of the app.
    routes: Cell<Option<u64>>,
    /// See [`Change::Opening`].
    opening: Cell<u64>,
    /// What the version that goes has said about its state.
    saved: RefCell<Option<String>>,
    /// Whose app this is, if it is not a part of this one.
    preview: Option<Rc<Preview>>,
    values: RefCell<HashMap<u32, Signal<Scalar>>>,
    places: RefCell<HashMap<u32, Place>>,
    rows: RefCell<HashMap<u32, Rows>>,
    /// Changes of what is not built yet, by its number. The elements that wait to be built
    /// have the values from before.
    late: RefCell<HashMap<u32, Change>>,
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
    /// What stands here for the elements that the package names.
    elements: RefCell<HashMap<u64, ElementRef>>,
    /// Screens and sheets of the package, by the place of what is in them.
    opened: RefCell<Vec<(u32, Opened)>>,
    /// What the package knows of the window and the theme.
    around: RefCell<Around>,
    look: RefCell<Look>,
    /// Which package this is, once it has started.
    place: Cell<u32>,
    /// Tells the package which screens the user sees, if it wants that.
    visits: RefCell<Option<Scope>>,
    closed: RefCell<Option<String>>,
    errors: RefCell<Vec<String>>,
}

/// A package that runs.
#[derive(Clone)]
pub struct Base(Rc<Inner>);

impl PartialEq for Base {
    /// Whether both are the same running package.
    fn eq(&self, other: &Base) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

const STATES: [AppState; 3] = [AppState::Active, AppState::Covered, AppState::Background];
const MODES: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

thread_local! {
    /// The packages that run, to tell them what others have learned.
    static RUNNING: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
    static LAST_PLACE: Cell<u32> = const { Cell::new(0) };
}

/// Tells what somebody has learned to every package, except the one that it comes from.
fn spread(news: &News, from: u32) {
    let running: Vec<Base> = RUNNING.with_borrow_mut(|all| {
        all.retain(|base| base.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).map(Base).collect()
    });
    for base in running {
        if base.0.place.get() != from {
            base.send(Event::News(news.write()));
        }
    }
}

fn around() -> Around {
    let size = crate::window_size();
    let state = crate::app_state();
    Around {
        width: size.width,
        height: size.height,
        text_scale: crate::text_scale(),
        state: STATES.iter().position(|own| *own == state).unwrap_or(0) as u8,
        is_keyboard_visible: crate::keyboard_visible(),
        mode: crate::theme_mode() as u8,
        address: crate::address(),
    }
}

impl Base {
    /// Checks the package and gets it ready. Nothing of the app runs yet.
    pub fn load(package: &[u8]) -> Result<Base, String> {
        open(package).map(Base::from)
    }

    /// Another app, to look at in this one. It shows with [`WHOLE`] as the component.
    pub fn preview(package: &[u8], preview: Preview) -> Result<Base, String> {
        let mut door = Door::open(package)?;
        let preview = Rc::new(preview);
        door.is_of(preview.clone());
        Ok(Base::new(door, Some(preview)))
    }

    /// Ends the package. Its screens close, and nothing that it has started goes on.
    pub fn close(&self) {
        self.close_opened();
        self.show_nothing();
        self.uncover_all();
        self.leave();
        self.0.closed.replace(Some("closed".into()));
    }

    fn from(door: Door) -> Base {
        Base::new(door, None)
    }

    fn new(door: Door, preview: Option<Rc<Preview>>) -> Base {
        let base = Base(Rc::new(Inner {
            version: RefCell::default(),
            door: RefCell::new(door),
            waiting: RefCell::default(),
            is_applying: Cell::new(false),
            last: Cell::new(0),
            roots: RefCell::default(),
            stands: RefCell::default(),
            early: RefCell::default(),
            titled: RefCell::default(),
            routes: Cell::default(),
            opening: Cell::default(),
            saved: RefCell::default(),
            preview,
            values: RefCell::default(),
            places: RefCell::default(),
            rows: RefCell::default(),
            late: RefCell::default(),
            signals: RefCell::default(),
            callbacks: RefCell::default(),
            focuses: RefCell::default(),
            scrolls: RefCell::default(),
            calls: RefCell::default(),
            sheets: RefCell::default(),
            covers: RefCell::default(),
            elements: RefCell::default(),
            opened: RefCell::default(),
            around: RefCell::default(),
            look: RefCell::default(),
            place: Cell::new(0),
            visits: RefCell::default(),
            closed: RefCell::default(),
            errors: RefCell::default(),
        }));
        knows_screens(&base.0);
        listen_to_the_app();
        base
    }

    fn is_version(&self, version: Version) {
        self.0.version.replace(Some(version));
    }

    fn version(&self) -> Option<(String, Option<u64>)> {
        self.0.version.borrow().as_ref().map(|version| (version.package.clone(), version.made))
    }

    /// The patch that this is, as long as it has not shown that it works.
    fn unproven(&self) -> Option<u64> {
        self.0.version.borrow().as_ref().filter(|version| !version.has_worked.get()).and_then(|version| version.made)
    }

    fn has_worked(&self) {
        if let Some(Version { package, made: Some(made), has_worked }) = &*self.0.version.borrow() {
            has_worked.set(true);
            keeper::note_that_it_works(package, *made);
        }
    }

    /// Before the first component. The package gets numbers of its own and hears what the app
    /// knows by now.
    fn start(&self) {
        let place = LAST_PLACE.get() + 1;
        LAST_PLACE.set(place);
        self.0.place.set(place);
        let AppInfo { mut name, mut id, mut version, mut build, mut variant } = crate::app_info();
        if let Some(own) = &self.0.preview {
            (name, id, version) = (own.name.clone(), own.id.clone(), own.version.clone());
            (build, variant) = (own.build, own.variant.clone());
        }
        let news = inside::all_news().iter().map(News::write).collect();
        self.send(Event::Start(Start {
            platform: platform_name().into(),
            place,
            news,
            name,
            id,
            version,
            build,
            variant,
            state: self.0.saved.take(),
        }));
        RUNNING.with_borrow_mut(|all| {
            if !all.iter().any(|base| base.ptr_eq(&Rc::downgrade(&self.0))) {
                all.push(Rc::downgrade(&self.0));
            }
        });
    }

    /// Takes back what this version wanted of the phone.
    fn leave(&self) {
        let watching = self.0.visits.take();
        drop(watching);
        if let Some(routes) = self.0.routes.take() {
            of_package::leaves(routes);
        }
        merge::leave(self.0.place.get());
    }

    /// One component of the package, to stand anywhere among native ones. All that are
    /// mounted share the package's memory, and each has its own state.
    pub fn mount(&self, component: &str, props: Props) -> Node {
        if self.0.place.get() == 0 {
            self.start();
        }
        let base = self.clone();
        effect(move || {
            let look = element::look(&crate::theme());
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
                base.send(Event::Write(number, crate::patches::protocol::write(&now)));
            }
        });
        node
    }

    fn screen(&self, builder: u32, opened: impl FnOnce() -> Opened + 'static) -> Node {
        let row: Linked<u64> = None;
        let (id, node) = self.root(None, |id| Event::Build { id, builder, row });
        let base = self.clone();
        // A handle to a sheet is there when its content has been built.
        crate::after(0, move || {
            if base.0.roots.borrow().contains_key(&id) {
                base.0.opened.borrow_mut().push((id, opened()));
            }
        });
        node
    }

    /// Asks the package to build something, and shows it for as long as the scope lives.
    fn root(&self, component: Option<(String, Vec<Passed>)>, ask: impl FnOnce(u32) -> Event) -> (u32, Node) {
        let (id, place) = (self.fresh(), Place::new(Vec::new()));
        let header: Header = signal(Default::default());
        let wants_returns = Rc::new(Cell::new(false));
        let (context, here) = (Context::current(), Rc::new(inside::here()));
        let root =
            Root { place: place.clone(), header, component, context, here, wants_returns: wants_returns.clone() };
        self.0.roots.borrow_mut().insert(id, root);
        let base = self.clone();
        crate::on_return(move || {
            if wants_returns.get() {
                base.send(Event::Returned(id));
            }
        });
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

    /// Notes a stack or a tab of the package, which is being built.
    fn stand(&self, id: u32) {
        let wants_returns = Rc::new(Cell::new(self.0.early.borrow_mut().remove(&id)));
        let wants = wants_returns.clone();
        let stand = Stand { context: Context::current(), here: Rc::new(inside::here()), wants_returns };
        self.keep(|inner| &inner.stands, id, stand);
        let base = self.clone();
        crate::on_return(move || {
            if wants.get() {
                base.send(Event::Returned(id));
            }
        });
    }

    fn title_bar(&self, header: Header) {
        let (base, context) = (self.clone(), crate::Context::current());
        let shown = RefCell::new(None::<Scope>);
        effect(move || {
            let (title, actions) = header.get();
            drop(shown.take());
            if title.is_empty() && actions.is_empty() {
                return;
            }
            let build = || {
                if !title.is_empty() {
                    crate::set_title(move || title.clone());
                }
                for Action { icon, label, leading, destructive, on_click } in actions {
                    let base = base.clone();
                    let run = move || base.send(Event::Call(on_click, crate::patches::protocol::Argument::Nothing));
                    let button = crate::header_action(icon.map(name), label, run);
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
    ///
    /// While developing, signals keep their values and screens with an address open again.
    pub fn swap(&self, package: &[u8]) -> Result<(), String> {
        let door = match &self.0.preview {
            Some(preview) => {
                let mut door = Door::open(package)?;
                door.is_of(preview.clone());
                door
            }
            None => open(package)?,
        };
        self.put_in(door);
        Ok(())
    }

    fn close_opened(&self) {
        let opened: Vec<Opened> = self.0.opened.borrow().iter().rev().map(|(_, opened)| *opened).collect();
        for opened in opened {
            match opened {
                Opened::Screen => crate::pop(),
                Opened::Sheet(sheet) => sheet.dismiss(),
                Opened::Cover => {}
            }
        }
    }

    fn put_in(&self, door: Door) {
        self.send(Event::Save);
        let has_routes = self.0.routes.get().is_some();
        if has_routes {
            crate::router::remember();
        }
        self.close_opened();
        // First everything of the old one goes, since the new one counts from 1 again.
        self.show_nothing();
        self.0.waiting.borrow_mut().clear();
        self.0.late.borrow_mut().clear();
        self.0.calls.borrow_mut().clear();
        self.0.sheets.borrow_mut().clear();
        self.0.elements.borrow_mut().clear();
        self.0.early.borrow_mut().clear();
        self.uncover_all();
        self.0.door.replace(door);
        knows_screens(&self.0);
        self.0.closed.replace(None);
        self.leave();
        self.start();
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
        if has_routes {
            crate::router::restore();
        }
        self.send(Event::Resumed);
    }

    fn show_nothing(&self) {
        let roots: Vec<Root> = self.0.roots.borrow().values().cloned().collect();
        for Root { place, header, .. } in roots {
            // One may have stood in another, and be gone with it.
            if place.now.is_alive() {
                header.set(Default::default());
                place.put(Vec::new());
            }
        }
    }

    /// What code of the app would find where the package opens something.
    fn at(&self, from: Option<u32>) -> Context {
        let Some(id) = from else { return Context::default() };
        let of_root = self.0.roots.borrow().get(&id).map(|root| root.context.clone());
        let of_stand = || self.0.stands.borrow().get(&id).map(|stand| stand.context.clone());
        of_root.or_else(of_stand).unwrap_or_default()
    }

    fn uncover_all(&self) {
        // Taken out first, since what ends in them may ask for this list.
        let covers: Vec<Scope> = self.0.covers.borrow_mut().drain().map(|(_, scope)| scope).collect();
        drop(covers);
    }

    /// The name here for an element that the package names.
    fn named(&self, id: u64) -> ElementRef {
        if let Some(known) = self.0.elements.borrow().get(&id) {
            return *known;
        }
        let own = crate::element_ref();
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
        let now = match self.since(id) {
            Some(Change::Write(_, bytes)) => {
                if let Ok(value) = crate::patches::protocol::read(&bytes) {
                    own.set(value);
                }
                bytes
            }
            _ => now,
        };
        let last = Rc::new(RefCell::new(now));
        let received = last.clone();
        let receive = move |bytes: &[u8]| {
            received.replace(bytes.to_vec());
            if let Ok(value) = crate::patches::protocol::read(bytes)
                && own.is_alive()
            {
                own.set(value);
            }
        };
        let shared: Shared = (last.clone(), Rc::new(receive));
        self.keep(|inner| &inner.signals, id, shared);
        let base = self.clone();
        effect(move || {
            let bytes = crate::patches::protocol::write(&own.get());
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
                self.leave();
                // What it wanted to change on the screen never leaves its memory.
                self.0.closed.replace(Some(message.clone()));
                self.show_nothing();
                keeper::failed(self, &message);
            }
        }
    }

    fn show(&self, id: u32, elements: Vec<Element>) {
        let place = self.0.roots.borrow().get(&id).map(|root| root.place.clone());
        if let Some(place) = place {
            place.put(elements);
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
        let platform = inside::platform();
        let base = self.clone();
        match change {
            Change::Show(id, elements) => self.show(id, elements),
            Change::Set(id, value) => {
                let own = self.0.values.borrow().get(&id).copied();
                match own {
                    Some(own) => own.set(value),
                    None => self.later(id, Change::Set(id, value)),
                }
            }
            Change::Children(id, elements) => {
                let place = self.0.places.borrow().get(&id).cloned();
                match place {
                    Some(place) => place.put(elements),
                    None => self.later(id, Change::Children(id, elements)),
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
                } else {
                    self.later(id, Change::Rows(id, rows));
                }
            }
            Change::Write(id, bytes) => {
                let receive = self.0.signals.borrow().get(&id).map(|(_, receive)| receive.clone());
                match receive {
                    Some(receive) => receive(&bytes),
                    None => self.later(id, Change::Write(id, bytes)),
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
                match focus {
                    Some(focus) if take => focus.take(),
                    Some(focus) => focus.release(),
                    None => self.later(id, Change::Focus(id, take)),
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
                } else {
                    self.later(id, Change::Scroll(id, wish));
                }
            }
            Change::Header(id, title, actions) => {
                let of_root = self.0.roots.borrow().get(&id).map(|root| root.header);
                let header = of_root.or_else(|| self.0.titled.borrow().get(&id).copied());
                match header {
                    Some(header) => header.set((title, actions)),
                    None => self.later(id, Change::Header(id, title, actions)),
                }
            }
            Change::Push { title, builder, replaces, from } => {
                let build = move || base.screen(builder, || Opened::Screen);
                self.at(from).run(|| if replaces { crate::replace(title, build) } else { crate::push(title, build) });
            }
            Change::Cover { id, builder, from } => {
                let content = move || base.screen(builder, || Opened::Cover);
                let ((), scope) = Scope::run(|| self.at(from).run(|| crate::cover(true, content)));
                self.0.covers.borrow_mut().insert(id, scope);
            }
            Change::Uncover(id) => {
                let gone = self.0.covers.borrow_mut().remove(&id);
                drop(gone);
            }
            Change::Sheet { id, builder, from } => {
                let own = Rc::new(Cell::new(None));
                let (handle, content) = (own.clone(), base.clone());
                let open = move || {
                    Sheet::open(move || {
                        content.screen(builder, move || handle.get().map_or(Opened::Screen, Opened::Sheet))
                    })
                };
                let sheet = self.at(from).run(open);
                own.set(Some(sheet));
                self.0.sheets.borrow_mut().insert(id, sheet);
                sheet.on_dismiss(move |by| {
                    base.0.sheets.borrow_mut().remove(&id);
                    if by == Dismissed::ByUser {
                        base.send(Event::SheetClosed(id));
                    }
                });
            }
            Change::Ask(crate::patches::protocol::Question { title, message, action, cancel, destructive, agreed }) => {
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
                    crate::router::open_address(&address);
                }
            },
            Change::Timer { id, milliseconds } => crate::after(milliseconds, move || base.send(Event::Done(id))),
            Change::Frame(id) => platform.frame(Box::new(move |time| base.send(Event::Frame(id, time)))),
            // A package cannot read files by itself.
            Change::Http { id, url, .. } if url.starts_with("file://") => {
                let path = crate::router::decode(url.trim_start_matches("file://"), false);
                let read = std::fs::read(&path).map_err(|error| format!("Could not read {path}: {error}"));
                let answer =
                    read.map(|body| crate::patches::protocol::Response { status: 200, headers: Vec::new(), body });
                crate::after(0, move || base.send(Event::Response(id, answer)));
            }
            Change::Http { id, method, url, headers, body } => {
                Request { method, url, headers, body }.send(move |response| {
                    let response = response.map(|crate::Response { status, body, headers }| {
                        crate::patches::protocol::Response { status, headers, body }
                    });
                    base.send(Event::Response(id, response));
                });
            }
            Change::Call { id, module, swift, kotlin, js, function, arguments, events } => {
                let arguments = self.with_own_elements(arguments);
                let call = NativeCall {
                    module: name(module),
                    swift: name(swift),
                    kotlin: name(kotlin),
                    js: name(js),
                    function: name(function),
                    arguments,
                    events,
                    reply: Rc::new(move |answer| base.send(Event::Answer(id, answer.to_string()))),
                };
                let cancel = merge::call(self.0.place.get(), call);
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
                        crate::Color::Custom(name) => theme.custom_alpha(name, light, light_alpha, dark, dark_alpha),
                        role => theme.color(role, light, dark),
                    };
                }
                crate::set_theme(if let Some(font) = font { theme.font(font) } else { theme });
            }
            Change::Mode(mode) => {
                // Known already, so it does not go back.
                self.0.around.borrow_mut().mode = mode;
                crate::set_theme_mode(MODES[usize::from(mode).min(2)]);
            }
            Change::News(news) => {
                if let Some(news) = News::read(&news) {
                    spread(&news, self.0.place.get());
                    news.hear();
                }
            }
            Change::Returns(id) => {
                if let Some(root) = self.0.roots.borrow().get(&id) {
                    root.wants_returns.set(true);
                } else if let Some(stand) = self.0.stands.borrow().get(&id) {
                    stand.wants_returns.set(true);
                } else {
                    self.0.early.borrow_mut().insert(id);
                }
            }
            Change::Visits => {
                if self.0.visits.borrow().is_none() {
                    let ((), scope) = Scope::run(|| {
                        crate::on_screen(move |visit| {
                            base.send(Event::Visited {
                                address: visit.address().to_string(),
                                route: visit.route().to_string(),
                                title: visit.title().to_string(),
                                is_sheet: visit.is_sheet(),
                                is_return: visit.is_return(),
                            });
                        });
                    });
                    self.0.visits.replace(Some(scope));
                }
            }
            Change::At(address, route) => {
                if self.0.routes.get().is_none() {
                    let base = Rc::downgrade(&self.0);
                    let open = move |address: &str| {
                        if let Some(base) = base.upgrade() {
                            Base(base).send(Event::Open(address.into()));
                        }
                    };
                    self.0.routes.set(Some(of_package::comes(open)));
                }
                of_package::is_at(address, name(route));
            }
            Change::Opening => self.0.opening.set(of_package::begin_move()),
            Change::Opened(opened) => {
                of_package::end_move(self.0.opening.get(), opened.map(|(address, route)| (address, name(route))));
            }
            Change::Saved(state) => {
                self.0.saved.replace(Some(state));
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

    /// Keeps a change for what the backend has not built yet. If there is nothing like that,
    /// it is about something that is gone.
    fn later(&self, id: u32, change: Change) {
        let is_built = |place: &Place| place.is_built();
        let is_all_there = self.0.roots.borrow().values().all(|root| is_built(&root.place))
            && self.0.places.borrow().values().all(is_built);
        let mut late = self.0.late.borrow_mut();
        if is_all_there {
            late.clear();
            return;
        }
        let change = match (late.remove(&id), change) {
            // Only what is in new rows comes along, so those from before stay.
            (Some(Change::Rows(_, before)), Change::Rows(id, rows)) => {
                let mut before: HashMap<u32, Option<Element>> = before.into_iter().collect();
                let with = |(row, element): (u32, Option<Element>)| (row, element.or_else(|| before.remove(&row)?));
                Change::Rows(id, rows.into_iter().map(with).collect())
            }
            (_, change) => change,
        };
        late.insert(id, change);
    }

    /// What has changed since the package described the thing with this number.
    fn since(&self, id: u32) -> Option<Change> {
        self.0.late.borrow_mut().remove(&id)
    }

    fn children(&self, place: Place) -> Node {
        let base = self.clone();
        let Place { now: place, built } = place;
        Node::switch(
            move || place.with(|(times, _)| *times),
            move |times| {
                built.set(Some(times));
                let elements = place.with_untracked(|(_, elements)| elements.clone());
                elements.iter().map(|element| base.element(element)).collect()
            },
        )
    }
}

/// Lets the package ask which of its screens the user sees.
/// Has to come before the app calls native code: a package that opens later could not know
/// what the app has wanted before, such as its shortcuts.
fn listen_to_the_app() {
    inside::on_news(|news| spread(&news, merge::APP));
    inside::merge_calls(|call| merge::call(merge::APP, call));
}

fn knows_screens(inner: &Rc<Inner>) {
    let base = Rc::downgrade(inner);
    inner.door.borrow_mut().is_on_top(move |id| {
        let Some(base) = base.upgrade() else { return false };
        let of_root = base.roots.borrow().get(&id).map(|root| root.here.clone());
        let here = of_root.or_else(|| base.stands.borrow().get(&id).map(|stand| stand.here.clone()));
        here.is_some_and(|here| here.is_on_top())
    });
}

fn open(package: &[u8]) -> Result<Door, String> {
    let door = Door::open(package)?;
    own::check(&door.shapes)?;
    Ok(door)
}

type Pass = Box<dyn FnOnce(&Base) -> Passed>;

/// What a native component gives to one of a package, in the order that it expects.
#[derive(Default)]
pub struct Props(Vec<Pass>);

impl Props {
    pub fn value(mut self, value: &impl Serialize) -> Self {
        let bytes = crate::patches::protocol::write(value);
        self.0.push(Box::new(move |_| Passed::Value(bytes)));
        self
    }

    /// Both sides can change it, and both see that.
    pub fn signal<T: Serialize + DeserializeOwned + Clone + 'static>(mut self, own: Signal<T>) -> Self {
        self.0.push(Box::new(move |base| {
            let (id, now) = (base.fresh(), crate::patches::protocol::write(&own.get_untracked()));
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
