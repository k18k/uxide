//! The components of the app itself, which its packages can use, and the packages that it
//! has installed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use crate::patches::protocol::{Argument, Event, Passed};
use crate::view::{Color, IntoView, Node, Prop, Text, View};
use crate::{Signal, signal};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::Base;
use super::door::{Door, Shapes};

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
    crate::patches::protocol::read(bytes).expect("the shapes were compared")
}

/// Builds a component of the app for a package.
pub fn build(base: &Base, name: &str, given: &[Passed]) -> Node {
    // Only in a preview; the package was checked otherwise.
    let Some(entry) = entry(name) else { return not_here(name) };
    (entry.build)(&Given { base: base.clone(), all: given.to_vec() })
}

/// Stands for native code of an app that is looked at in another one.
pub fn not_here(name: &str) -> Node {
    let mut text = Text::new();
    text.content =
        Prop::Static(format!("`{name}` has native code of its own, which no preview has. See it with `uxide run`."));
    text.font_size = Some(13.0);
    text.color = Some(Prop::Static(Color::SecondaryText));
    let mut place = View::new();
    place.padding.all = 12.0;
    place.corner_radius = 8.0;
    place.background = Some(Prop::Static(Color::Surface.into()));
    place.children = vec![text.into_view()];
    place.into_view()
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
    has_all(name, &base.components())?;
    keep(name, &base);
    Ok(base)
}

/// Whether a package has every component that the app expects in it.
pub fn has_all(name: &str, has: &[String]) -> Result<(), String> {
    for entry in entries().iter().filter(|entry| entry.package == Some(name)) {
        if !has.iter().any(|own| own == entry.name) {
            return Err(format!("the package has no `{}`", entry.name));
        }
    }
    Ok(())
}

pub fn installed(name: &str) -> Option<Base> {
    PACKAGES.with_borrow(|packages| packages.get(name).cloned())
}

pub fn keep(name: &str, base: &Base) {
    PACKAGES.with_borrow_mut(|packages| packages.insert(name.to_string(), base.clone()));
}

pub fn all_installed() -> Vec<(String, Base)> {
    PACKAGES.with_borrow(|packages| packages.iter().map(|(name, base)| (name.clone(), base.clone())).collect())
}

/// What a patch has to fit, and what is in these files, as JSON for `uxide patch`. It loads
/// the app on the computer that builds it, because only the app knows its types.
pub fn describe(files: impl Iterator<Item = String>) -> String {
    let part = |name: &str, shape: &str| serde_json::json!({ "name": name, "shape": shape });
    let parts = |all: &[(String, String)]| all.iter().map(|(name, shape)| part(name, shape)).collect::<Vec<_>>();
    let mut app: Vec<_> = entries()
        .iter()
        .map(|entry| serde_json::json!({ "name": entry.name, "package": entry.package, "shape": (entry.shape)() }))
        .collect();
    app.sort_by_key(|entry| entry["name"].to_string());
    let packages: Vec<_> = files
        .map(|file| {
            let opened = std::fs::read(&file).map_err(|error| error.to_string()).and_then(|bytes| Door::open(&bytes));
            match opened {
                Ok(door) => serde_json::json!({ "has": parts(&door.shapes.has), "needs": parts(&door.shapes.needs) }),
                Err(error) => serde_json::json!({ "error": error }),
            }
        })
        .collect();
    serde_json::json!({ "version": crate::patches::protocol::VERSION, "app": app, "packages": packages }).to_string()
}
