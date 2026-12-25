//! What a property of an element takes: a value, a closure or a signal.

use std::rc::Rc;

use crate::reactive::Signal;
use crate::view::Prop;

/// What fits a property that can change: a value, a closure without arguments
/// that returns one, or a signal that holds one. The last two keep the
/// property up to date.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Greeting() -> impl IntoView {
///     let name = signal("Ada".to_string());
///     let greeting = move || format!("Hello, {}", name.get());
///     ux! {
///         View {
///             Text { text: greeting }
///             Text { text: name }
///             Text { text: "fixed" }
///             Button { on_click: move || name.set("Grace".into()), "Next" }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(Greeting);
/// app.click("Next");
/// assert_eq!(app.texts(), ["Hello, Grace", "Grace", "fixed"]);
/// ```
///
/// `M` only keeps the kinds apart; the compiler finds it by itself.
#[diagnostic::on_unimplemented(
    message = "this property takes `{T}`, not `{Self}`",
    label = "expected a `{T}`, a closure like `move || …` that returns one, or a signal of it"
)]
pub trait IntoProp<T, M> {
    fn into_prop(self) -> Prop<T>;
}

/// The kinds of [`IntoProp`].
#[doc(hidden)]
pub mod kind {
    pub struct Value;
    pub struct Number;
    pub struct Closure;
    pub struct Live;
    pub struct Ready;
}

impl<T, V: Into<T>> IntoProp<T, kind::Value> for V {
    fn into_prop(self) -> Prop<T> {
        Prop::Static(self.into())
    }
}

/// So that `count: 3` works: a bare number is an `i32`.
impl IntoProp<usize, kind::Number> for i32 {
    fn into_prop(self) -> Prop<usize> {
        Prop::Static(self.max(0) as usize)
    }
}

impl<T, V: Into<T>, F: Fn() -> V + 'static> IntoProp<T, kind::Closure> for F {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self().into()))
    }
}

impl<T, V: Into<T> + Clone + 'static> IntoProp<T, kind::Live> for Signal<V> {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get().into()))
    }
}

/// For a component that hands one of its own properties on.
impl<T> IntoProp<T, kind::Ready> for Prop<T> {
    fn into_prop(self) -> Prop<T> {
        self
    }
}

/// A component with a `Prop<String>` takes a fixed value like any other.
impl<T> From<T> for Prop<T> {
    fn from(value: T) -> Prop<T> {
        Prop::Static(value)
    }
}

impl From<&str> for Prop<String> {
    fn from(value: &str) -> Prop<String> {
        Prop::Static(value.to_string())
    }
}

impl<T: Clone + 'static> From<Signal<T>> for Prop<T> {
    fn from(signal: Signal<T>) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || signal.get()))
    }
}
