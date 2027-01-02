//! Context: values a component makes available to everything below it,
//! without passing them through every component in between.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[derive(Clone)]
//! struct Session { user: Signal<String> }
//!
//! #[component]
//! fn App() -> impl IntoView {
//!     provide_context(Session { user: signal("Ada".to_string()) });
//!     ux! { View { Greeting {} } }
//! }
//!
//! #[component]
//! fn Greeting() -> impl IntoView {
//!     let session = use_context::<Session>();
//!     let user = session.user;
//!     ux! { Text { "Hello, {user}" } }
//! }
//!
//! let app = uxide::headless::Headless::mount(App);
//! assert_eq!(app.texts(), ["Hello, Ada"]);
//! ```
//!
//! A value provided inside a `#[component]` is seen by that component and
//! everything it builds, including handlers, `if`/`for`/`match` bodies, list
//! rows and screens pushed from there. It is not seen by the component's
//! parent or siblings. Put signals in the context to share state that changes.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// One provided value; older values hang off `parent`.
struct Entry {
    kind: TypeId,
    value: Box<dyn Any>,
    parent: Context,
}

/// The values visible at some point of the tree. Cheap to copy and keep.
#[derive(Clone, Default)]
pub struct Context(Option<Rc<Entry>>);

thread_local! {
    /// Not dropped when a thread ends, see `tasks`.
    static CURRENT: RefCell<ManuallyDrop<Context>> = RefCell::default();
}

/// Returns the old one, so that it is dropped after the borrow.
fn swap(context: Context) -> Context {
    CURRENT.with_borrow_mut(|current| std::mem::replace(&mut **current, context))
}

impl Context {
    /// The context at the place being built right now. Backends and the
    /// framework capture it for anything that runs later.
    pub fn current() -> Context {
        CURRENT.with_borrow(|current| Context::clone(current))
    }

    /// Runs `build` with this context in effect, then restores the previous one.
    pub fn run<R>(&self, build: impl FnOnce() -> R) -> R {
        let outer = swap(self.clone());
        let _restore = Restore(Some(outer));
        build()
    }

    /// The context for what an `if`, `match` or `for` at this place builds later: a form sorts that in here.
    pub(crate) fn here() -> Context {
        match try_use_context::<Order>() {
            Some(order) => Context::current().with(Order { way: order.place(), ..order }),
            None => Context::current(),
        }
    }

    /// The same for one row of a loop, and its position, which changes when rows before it come and go.
    pub(crate) fn row(&self) -> (Context, Option<Position>) {
        let Some(order) = self.run(try_use_context::<Order>) else { return (self.clone(), None) };
        let position = Position::default();
        let way = order.way.iter().chain([&position]).cloned().collect();
        (self.with(Order { way, ..order }), Some(position))
    }

    fn with<T: 'static>(&self, value: T) -> Context {
        Context(Some(Rc::new(Entry { kind: TypeId::of::<T>(), value: Box::new(value), parent: self.clone() })))
    }

    /// Wraps a handler so that it runs with the context of the place where
    /// it was created.
    pub fn bind(handler: impl Fn() + 'static) -> impl Fn() + 'static {
        let context = Context::current();
        move || context.run(&handler)
    }

    /// Like [`Context::bind`], for a handler that takes an argument.
    pub fn bind_with<A>(handler: impl Fn(A) + 'static) -> impl Fn(A) + 'static {
        let context = Context::current();
        move |argument| context.run(|| handler(argument))
    }
}

/// A number that says what comes first, among those with the same numbers before it.
pub(crate) type Position = Rc<Cell<u64>>;

/// Places compare like the lists of their numbers.
pub(crate) type Place = Rc<[Position]>;

/// From top to bottom, also where an `if` or a `for` puts something between two others later. A component is built
/// in the order in which it is written, so counting is enough, with a new level in each of those. Only there below a
/// form: nobody else asks.
#[derive(Clone, Default)]
pub(crate) struct Order {
    way: Place,
    last: Position,
}

impl Order {
    /// The place of what is built now.
    pub(crate) fn place(&self) -> Place {
        self.last.set(self.last.get() + 1);
        self.way.iter().cloned().chain([Rc::new(Cell::new(self.last.get()))]).collect()
    }
}

/// Wraps a handler of an element. The inspector tells by its name and place
/// what has started a change.
#[track_caller]
pub(crate) fn handler(name: &'static str, handler: impl Fn() + 'static) -> impl Fn() + 'static {
    let run = handler_with(name, move |()| handler());
    move || run(())
}

/// Like [`handler`], for one that takes an argument.
#[track_caller]
pub(crate) fn handler_with<A>(name: &'static str, handler: impl Fn(A) + 'static) -> impl Fn(A) + 'static {
    let (context, place) = (Context::current(), std::panic::Location::caller());
    move |argument| {
        let _cause = crate::inspect::because(name, place);
        context.run(|| handler(argument));
    }
}

/// The component that is being built, for the inspector.
#[derive(Clone, Copy)]
pub(crate) struct Component(pub &'static str);

/// Puts the previous context back, also when a panic unwinds.
pub(crate) struct Restore(Option<Context>);

impl Restore {
    pub(crate) fn later() -> Restore {
        Restore(Some(Context::current()))
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        if let Some(context) = self.0.take() {
            swap(context);
        }
    }
}

/// Marks the start of a component: what it provides stays inside it. The
/// `#[component]` attribute calls this; keep the returned value alive until
/// the component has built its view.
pub fn enter(name: &'static str) -> impl Drop {
    let restore = Restore::later();
    if cfg!(debug_assertions) {
        provide_context(Component(name));
    }
    restore
}

/// Makes `value` available to everything built from here on, inside the
/// current component.
pub fn provide_context<T: Clone + 'static>(value: T) {
    CURRENT.with_borrow_mut(|current| {
        let current = &mut **current;
        *current = current.with(value);
    });
}

/// The nearest value of type `T` provided above, if any.
pub fn try_use_context<T: Clone + 'static>() -> Option<T> {
    CURRENT.with_borrow(|current| {
        let mut entry = current.0.as_ref();
        while let Some(found) = entry {
            if found.kind == TypeId::of::<T>() {
                return found.value.downcast_ref::<T>().cloned();
            }
            entry = found.parent.0.as_ref();
        }
        None
    })
}

/// The nearest value of type `T` provided above.
///
/// # Panics
///
/// Panics, naming the type, if no component above provided one.
#[track_caller]
pub fn use_context<T: Clone + 'static>() -> T {
    try_use_context().unwrap_or_else(|| {
        panic!(
            "no `{}` in the context: a component above this one must call `provide_context` with it",
            std::any::type_name::<T>()
        )
    })
}
