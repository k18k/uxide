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
use std::cell::RefCell;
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
        let entry = Entry { kind: TypeId::of::<T>(), value: Box::new(value), parent: current.clone() };
        *current = Context(Some(Rc::new(entry)));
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
