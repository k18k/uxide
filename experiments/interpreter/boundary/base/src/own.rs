//! The components of the app itself, which its packages can use, and the packages that it
//! has installed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use protocol::{Argument, Event, Passed};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uxide::view::Node;
use uxide::{Signal, signal};

use crate::Base;
use crate::door::Shapes;

/// A component of the app, as the attribute on it describes it.
pub struct Entry {
    name: &'static str,
    /// The package that can replace it. A native one has none.
    package: Option<&'static str>,
    shape: fn() -> String,
    build: fn(&Given) -> Node,
}

/// Filled before `main`, so nothing else of the app may be used there.
static ENTRIES: Mutex<Vec<&'static Entry>> = Mutex::new(Vec::new());

thread_local! {
    static PACKAGES: RefCell<HashMap<String, Base>> = RefCell::default();
}

impl Entry {
    pub const fn new(
        name: &'static str,
        package: Option<&'static str>,
        shape: fn() -> String,
        build: fn(&Given) -> Node,
    ) -> Entry {
        Entry { name, package, shape, build }
    }

    pub fn register(&'static self) {
        if let Ok(mut entries) = ENTRIES.lock() {
            entries.push(self);
        }
    }
}

fn entries() -> Vec<&'static Entry> {
    ENTRIES.lock().map(|entries| entries.clone()).unwrap_or_default()
}

fn entry(name: &str) -> Option<&'static Entry> {
    entries().into_iter().find(|entry| entry.name == name)
}

/// What a component of a package has given to one of the app.
pub struct Given {
    base: Base,
    all: Vec<Passed>,
}

impl Given {
    pub fn value<T: DeserializeOwned>(&self, at: usize) -> T {
        match self.all.get(at) {
            Some(Passed::Value(bytes)) => known(bytes),
            _ => panic!("property {at} is no value"),
        }
    }

    #[track_caller]
    pub fn signal<T: Serialize + DeserializeOwned + Clone + 'static>(&self, at: usize) -> Signal<T> {
        let Some(Passed::Signal(id, bytes)) = self.all.get(at) else { panic!("property {at} is no signal") };
        let own = signal(known::<T>(bytes));
        self.base.link(*id, own, bytes.clone());
        own
    }

    pub fn invoke(&self, at: usize) -> impl Fn(Vec<u8>) + use<> {
        let Some(Passed::Callback(id)) = self.all.get(at) else { panic!("property {at} is no callback") };
        let (id, base) = (*id, self.base.clone());
        move |arguments| base.send(Event::Call(id, Argument::Given(arguments)))
    }
}

fn known<T: DeserializeOwned>(bytes: &[u8]) -> T {
    protocol::read(bytes).expect("the shapes were compared")
}

/// Builds a component of the app for a package.
pub fn build(base: &Base, name: &str, given: &[Passed]) -> Node {
    let entry = entry(name).expect("the package was checked for it");
    (entry.build)(&Given { base: base.clone(), all: given.to_vec() })
}

/// Whether a package fits this app: what it has takes the same properties as here, and
/// what it uses is there.
pub fn check(shapes: &Shapes) -> Result<(), String> {
    for (name, shape) in &shapes.has {
        // A new one can only be used inside of the package.
        if let Some(own) = entry(name) {
            same(name, &(own.shape)(), shape)?;
        }
    }
    for (name, shape) in &shapes.needs {
        let own = entry(name).ok_or(format!("the package uses `{name}`, which this app does not have"))?;
        same(name, &(own.shape)(), shape)?;
    }
    Ok(())
}

fn same(name: &str, app: &str, package: &str) -> Result<(), String> {
    if app == package {
        return Ok(());
    }
    Err(format!("`{name}` has other properties in the package\n  in the app:     {app}\n  in the package: {package}"))
}

/// Shows the components of this package in place of those compiled into the app. After an
/// error the app goes on with what it had.
pub fn install(name: &str, package: &[u8]) -> Result<Base, String> {
    let base = Base::load(package)?;
    let has = base.components();
    for entry in entries().iter().filter(|entry| entry.package == Some(name)) {
        if !has.iter().any(|own| own == entry.name) {
            return Err(format!("the package has no `{}`", entry.name));
        }
    }
    PACKAGES.with_borrow_mut(|packages| packages.insert(name.to_string(), base.clone()));
    Ok(base)
}

pub fn package(name: &str) -> Option<Base> {
    PACKAGES.with_borrow(|packages| packages.get(name).cloned())
}
