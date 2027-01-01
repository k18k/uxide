//! Rules that only a server can run, such as one that asks a database: `#[uxv(server = a_function)]`.
//!
//! This crate knows neither a server nor its contexts. A framework makes of such a function a type with the same name
//! that implements [`ServerRule`], collects the rules of a value with [`Part::serve`], and runs them.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::marker::PhantomData;
use std::ops::Deref;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use crate::errors::{Check, Errors, Step};
use crate::{Json, Part, Place};

/// What a rule of the server says if it does not say yes.
pub enum Wrong {
    /// No more than that.
    Rule,
    /// With paths that begin at the value of the rule.
    Issues(Errors),
    /// The rule itself has failed, so nobody knows. The framework knows what this is.
    Failed(Box<dyn Any + Send>),
}

pub type Work<'a> = Pin<Box<dyn Future<Output = Result<(), Wrong>> + Send + 'a>>;

/// What the server has for its rules, by type.
#[derive(Clone, Copy, Default)]
pub struct Contexts<'a>(pub [Option<&'a (dyn Any + Send + Sync)>; 2]);

impl<'a> Contexts<'a> {
    pub fn find<C: Any>(self) -> &'a C {
        let found = self.0.into_iter().flatten().find_map(|one| one.downcast_ref());
        found.expect("the compiler has seen that this context is there")
    }
}

/// A function as the type of the same name.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no rule of the server",
    label = "expected a function with `#[rpc::server]`",
    note = "such as `#[rpc::server] async fn {Self}(value: &String, app: &App) -> bool`: an `async fn` whose last argument is a context"
)]
pub trait OnServer {
    /// The last argument. In an app, which does not know it, `()`.
    type Context;
}

#[diagnostic::on_unimplemented(
    message = "this function does not fit as a rule of the server here",
    label = "its arguments are not what the field can give",
    note = "it takes, in this order and only what it needs: `&` the value of the field, `&` the fields named in `server = name(…)`, `&{W}`, which is the whole here, `&uxv::Place`, and always `&` a context at the end",
    note = "if it has to read another whole, say which one at the struct: `#[uxv(in = TheWhole)]`"
)]
pub trait ServerRule<'a, V, Others, W, How>: OnServer {
    const NEEDS_WHOLE: bool;
    /// Nothing if it has nothing to say about this value.
    fn start(
        value: &'a V,
        others: Others,
        whole: Option<&'a W>,
        place: Place,
        contexts: Contexts<'a>,
    ) -> Option<Work<'a>>;
}

// How a field becomes an argument. Nobody writes these.
pub struct AsItIs;
pub struct Behind;
pub struct Within;
pub struct BehindWithin;

/// From a field to what a function takes: `&str` for a `String`, and what is in an `Option`.
pub trait Reach<T: ?Sized, How> {
    fn reach(&self) -> Option<&T>;
}

impl<T> Reach<T, AsItIs> for T {
    fn reach(&self) -> Option<&T> {
        Some(self)
    }
}

impl<V: Deref> Reach<V::Target, Behind> for V {
    fn reach(&self) -> Option<&V::Target> {
        Some(self)
    }
}

impl<V> Reach<V, Within> for Option<V> {
    fn reach(&self) -> Option<&V> {
        self.as_ref()
    }
}

impl<V: Deref> Reach<V::Target, BehindWithin> for Option<V> {
    fn reach(&self) -> Option<&V::Target> {
        self.as_deref()
    }
}

struct Waiting<'a> {
    path: Vec<Step>,
    rule: &'static str,
    work: Work<'a>,
}

/// Collects the rules of the server in a value, and knows where it is.
pub struct Serving<'a> {
    place: Place,
    contexts: Contexts<'a>,
    waiting: Vec<Waiting<'a>>,
    most: usize,
    is_too_many: bool,
}

/// Why there is no answer about the value.
pub enum Stopped {
    /// There is more to ask than the server allows.
    TooMany,
    Failed(Box<dyn Any + Send>),
}

impl<'a> Serving<'a> {
    pub fn new(contexts: Contexts<'a>, most: usize) -> Self {
        Serving { place: Place::default(), contexts, waiting: Vec::new(), most, is_too_many: false }
    }

    pub fn key<T>(&mut self, key: impl Into<std::borrow::Cow<'static, str>>, run: impl FnOnce(&mut Self) -> T) -> T {
        self.step(Step::Key(key.into()), run)
    }

    pub fn item<T>(&mut self, index: usize, run: impl FnOnce(&mut Self) -> T) -> T {
        self.step(Step::At(index), run)
    }

    fn step<T>(&mut self, step: Step, run: impl FnOnce(&mut Self) -> T) -> T {
        self.place.steps.push(step);
        let result = run(self);
        self.place.steps.pop();
        result
    }

    pub fn begin(&mut self) -> usize {
        std::mem::replace(&mut self.place.whole, self.place.steps.len())
    }

    pub fn from(&mut self, whole: usize) -> usize {
        std::mem::replace(&mut self.place.whole, whole)
    }

    pub fn rule<F: ServerRule<'a, V, Others, W, How>, W, V, Others, How>(
        &mut self,
        rule: &'static str,
        value: &'a V,
        others: Others,
        whole: Option<&'a W>,
    ) {
        if F::NEEDS_WHOLE && whole.is_none() {
            return;
        }
        if self.waiting.len() == self.most {
            self.is_too_many = true;
            return;
        }
        let place =
            Place { steps: self.place.steps.clone(), whole: if whole.is_some() { self.place.whole } else { 0 } };
        if let Some(work) = F::start(value, others, whole, place, self.contexts) {
            self.waiting.push(Waiting { path: self.place.steps.clone(), rule, work });
        }
    }

    /// Runs them, one after the other, until there are as many mistakes as anybody reads.
    pub async fn run(self) -> Result<Result<(), Errors>, Stopped> {
        if self.is_too_many {
            return Err(Stopped::TooMany);
        }
        let mut at = Check::default();
        for Waiting { path, rule, work } in self.waiting {
            match work.await {
                Ok(()) => continue,
                Err(Wrong::Failed(why)) => return Err(Stopped::Failed(why)),
                Err(Wrong::Rule) => at.stand(path, |at| at.issue(rule, None)),
                Err(Wrong::Issues(errors)) => {
                    at.stand(path, |at| errors.0.into_iter().for_each(|issue| at.inside(issue)));
                }
            }
            if at.is_full() {
                break;
            }
        }
        Ok(at.end(Some(())))
    }
}

/// Which contexts the rules of the server in a type need: `Of<C>` is `Send` only if a procedure with the context `C`
/// gives them all. It goes through `Send`, since there the compiler lets types contain each other.
#[diagnostic::on_unimplemented(
    message = "nobody knows which rules are in `{Self}`",
    note = "a type with an `impl Uxv` of your own needs one line: `uxv::plain!({Self});`"
)]
pub trait Asks {
    type Of<C>;
}

/// That a procedure with the context `Self` has an `X` for the rules of its input.
#[diagnostic::on_unimplemented(
    message = "a rule of the server needs `&{X}`, and this procedure has only `{Self}`",
    label = "the rules of this input need `&{X}`",
    note = "the rules get the context of the procedure, and the one with `#[rpc::root]`: take `{X}` as its first argument"
)]
pub trait Gives<X> {}

pub struct Needs<C, X>(PhantomData<(C, X, *const ())>);

// SAFETY: there is never a value of it. It only asks the compiler a question.
unsafe impl<C: Gives<X>, X: Sync> Send for Needs<C, X> {}

/// Compiles if a procedure with the context `C` can take a `T`.
pub fn asked<C, T: Asks>()
where
    T::Of<C>: Send,
{
}

/// For a type with an `impl Uxv` of your own, in which no rules are: it can stand anywhere.
///
/// ```
/// use uxv::{Check, Json, Schemas, Uxv};
///
/// struct Even(u32);
///
/// uxv::plain!(Even);
///
/// impl Uxv for Even {
///     fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
///         let number = u32::read(json, at)?;
///         if number % 2 == 1 {
///             at.issue("even", None);
///         }
///         Some(Even(number))
///     }
///     fn write(&self, out: &mut String) {
///         self.0.write(out);
///     }
///     fn schema(schemas: &mut Schemas) -> Json<'static> {
///         u32::schema(schemas).with("multipleOf", Json::Number("2".into()))
///     }
/// }
///
/// assert!(Vec::<Even>::from_json("[2, 4]").is_ok());
/// ```
#[macro_export]
macro_rules! plain {
    ($($kind:ty),* $(,)?) => {$(
        impl<W> $crate::Part<W> for $kind {}
        impl $crate::made::Asks for $kind {
            type Of<C> = ();
        }
    )*};
}

plain!(
    bool,
    char,
    String,
    (),
    Json<'static>,
    std::borrow::Cow<'static, str>,
    Step,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    f32,
    f64
);

macro_rules! holders {
    ($($kind:ty [$($name:ident),+ $(; $state:ident)?])*) => {$(
        impl<$($name: Asks),+ $(, $state)?> Asks for $kind {
            type Of<C> = PhantomData<($($name::Of<C>,)+)>;
        }
    )*};
}
holders! {
    Option<T> [T]
    Box<T> [T]
    Rc<T> [T]
    Arc<T> [T]
    Vec<T> [T]
    VecDeque<T> [T]
    BTreeSet<T> [T]
    HashSet<T, S> [T; S]
    (A,) [A]
    (A, B) [A, B]
    (A, B, D) [A, B, D]
    (A, B, D, E) [A, B, D, E]
    (A, B, D, E, F) [A, B, D, E, F]
    (A, B, D, E, F, G) [A, B, D, E, F, G]
    (A, B, D, E, F, G, H) [A, B, D, E, F, G, H]
    (A, B, D, E, F, G, H, I) [A, B, D, E, F, G, H, I]
}

impl<T: Asks, const COUNT: usize> Asks for [T; COUNT] {
    type Of<C> = T::Of<C>;
}
impl<K, V: Asks> Asks for BTreeMap<K, V> {
    type Of<C> = V::Of<C>;
}
impl<K, V: Asks, S> Asks for HashMap<K, V, S> {
    type Of<C> = V::Of<C>;
}

/// Collects the rules of something that `Part` says nothing about.
pub fn serve_items<'a, W, T: Part<W> + 'a>(items: impl IntoIterator<Item = &'a T>, whole: &'a W, at: &mut Serving<'a>) {
    for (index, item) in items.into_iter().enumerate() {
        at.item(index, |at| item.serve(whole, at));
    }
}
