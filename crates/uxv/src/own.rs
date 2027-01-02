//! Rules that are functions of the program. A rule gets what it asks for: see [`Rule`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

use crate::Place;
use crate::errors::{Check, Errors, Issue};
use crate::serve::{Serving, serve_items};
use crate::types::Key;

/// What a rule may return.
#[diagnostic::on_unimplemented(
    message = "a rule returns `bool` or `Result<(), uxv::Issue>`, and not `{Self}`",
    label = "this rule returns something else"
)]
pub trait Verdict {
    fn tell(self, rule: &'static str, at: &mut Check);
}

impl Verdict for bool {
    fn tell(self, rule: &'static str, at: &mut Check) {
        if !self {
            at.issue(rule, None);
        }
    }
}

/// With a path that begins at the value of the rule, so that a rule for a list can point at one item.
impl Verdict for Result<(), Issue> {
    fn tell(self, _: &'static str, at: &mut Check) {
        if let Err(issue) = self {
            at.inside(issue);
        }
    }
}

impl Verdict for Result<(), Errors> {
    fn tell(self, _: &'static str, at: &mut Check) {
        if let Err(errors) = self {
            errors.0.into_iter().for_each(|issue| at.inside(issue));
        }
    }
}

// How the compiler tells the kinds of functions apart. Nobody writes these.
pub struct Plain;
pub struct Whole;
pub struct Where;
pub struct WholeWhere;
/// A field that is named in the rule, as it is, or what it points to: `&str` for a `String`.
pub struct Same;
pub struct Target;
pub struct Direct<How>(How);
pub struct Inner<How>(How);
pub struct Pointed<How>(How);
pub struct InnerPointed<How>(How);

/// A function that fits a field. Its arguments stand in this order, and it leaves out what it does not need: its
/// value, the fields named in `rule = name(…)`, the whole, and [`Place`].
#[diagnostic::on_unimplemented(
    message = "this function does not fit as a rule here",
    label = "its arguments are not what the field can give",
    note = "a rule takes, in this order and only what it needs: `&` the value of the field, `&` the fields named in `rule = name(…)`, `&{W}`, which is the whole here, and `&uxv::Place`",
    note = "if it has to read another whole, say which one at the struct: `#[uxv(in = TheWhole)]`"
)]
pub trait Rule<V, Others, W, How> {
    const NEEDS_WHOLE: bool;
    fn run(self, name: &'static str, value: &V, others: Others, whole: Option<&W>, at: &mut Check);
}

pub trait Function<V: ?Sized, Others, W, How> {
    const NEEDS_WHOLE: bool;
    fn call(self, name: &'static str, value: &V, others: Others, whole: Option<&W>, at: &mut Check);
}

macro_rules! functions {
    ($( [$($name:ident $how:ident $($target:ident)?),* $(,)?] )*) => {$(
        functions!(@one Plain, false, [$($name $how $($target)?),*], [], []);
        functions!(@one Where, false, [$($name $how $($target)?),*], [], [&Place]);
        functions!(@one Whole, true, [$($name $how $($target)?),*], [&W], []);
        functions!(@one WholeWhere, true, [$($name $how $($target)?),*], [&W], [&Place]);
    )*};
    (@one $kind:ident, $needs:literal, [$($name:ident $how:ident $($target:ident)?),*], [$($whole:ty)?], [$($place:ty)?]) => {
        #[allow(non_snake_case, unused)]
        impl<'a, F, V: ?Sized, W, O: Verdict, $($name),*> Function<V, ($(&'a $name,)*), W, ($kind, $($how,)*)> for F
        where
            $($($name: $target,)?)*
            F: Fn(&V, $(functions!(@arg $name $($target)?),)* $($whole,)? $($place)?) -> O,
        {
            const NEEDS_WHOLE: bool = $needs;

            fn call(self, name: &'static str, value: &V, ($($name,)*): ($(&'a $name,)*), whole: Option<&W>, at: &mut Check) {
                functions!(@whole whole $($whole)?);
                let from = at.from(if $needs { at.place().whole } else { 0 });
                let verdict = functions!(@call self value [$($name)*] [$($whole => whole)?] [$($place => at)?]);
                at.from(from);
                verdict.tell(name, at);
            }
        }
    };
    (@arg $name:ident) => { &$name };
    (@arg $name:ident $target:ident) => { &<$name as Deref>::Target };
    (@whole $whole:ident) => {};
    (@whole $whole:ident $kind:ty) => { let Some($whole) = $whole else { return }; };
    (@call $rule:ident $value:ident [$($name:ident)*] [$($w:ty => $whole:ident)?] [$($p:ty => $at:ident)?]) => {
        $rule($value, $($name,)* $($whole,)? $($at.place())?)
    };
}
/// Each named field as it is or as what it points to, in every mixture: a rule takes `&str`, `&u32` and `&[Line]`
/// beside each other.
macro_rules! mixtures {
    ([$($done:tt)*]) => { functions! { [$($done)*] } };
    ([$($done:tt)*] $name:ident $($rest:ident)*) => {
        mixtures!([$($done)* $name Same,] $($rest)*);
        mixtures!([$($done)* $name Target Deref,] $($rest)*);
    };
}
mixtures!([]);
mixtures!([] A);
mixtures!([] A B);
mixtures!([] A B C);
mixtures!([] A B C D);
mixtures!([] A B C D E);

macro_rules! fits {
    ($how:ident, [$($bound:ident)?], $value:ty, $seen:ty, |$from:ident| $to:expr) => {
        impl<F, V $(: $bound)?, Others, W, How> Rule<$value, Others, W, $how<How>> for F
        where
            F: Function<$seen, Others, W, How>,
        {
            const NEEDS_WHOLE: bool = F::NEEDS_WHOLE;

            fn run(self, name: &'static str, $from: &$value, others: Others, whole: Option<&W>, at: &mut Check) {
                if let Some(value) = $to {
                    self.call(name, value, others, whole, at);
                }
            }
        }
    };
}
fits!(Direct, [], V, V, |value| Some(value));
fits!(Pointed, [Deref], V, V::Target, |value| Some(&**value));
// A rule that does not ask for the `Option` has nothing to say about `None`.
fits!(Inner, [], Option<V>, V, |value| value.as_ref());
fits!(InnerPointed, [Deref], Option<V>, V::Target, |value| value.as_deref());

/// Runs a rule at its time: without the whole while the data is read, and with it once all of it is there.
pub fn rule<W, F: Rule<V, Others, W, How>, V, Others, How>(
    rule: F,
    name: &'static str,
    value: &V,
    others: Others,
    whole: Option<&W>,
    at: &mut Check,
) {
    // A rule that reads the whole runs for a value that is right.
    if F::NEEDS_WHOLE == whole.is_some() && (whole.is_none() || at.is_right()) {
        rule.run(name, value, others, whole, at);
    }
}

/// Runs any rule once the whole is there.
pub fn late<W, F: Rule<V, Others, W, How>, V, Others, How>(
    rule: F,
    name: &'static str,
    value: &V,
    others: Others,
    whole: Option<&W>,
    at: &mut Check,
) {
    if at.is_right() {
        rule.run(name, value, others, whole, at);
    }
}

/// Runs a rule of a struct, for which all of its fields have to be right.
pub fn of_all<W, F: Rule<V, (), W, How>, V, How>(
    rule: F,
    name: &'static str,
    value: &V,
    whole: Option<&W>,
    at: &mut Check,
) {
    if (whole.is_some() || !F::NEEDS_WHOLE) && at.is_right() {
        rule.run(name, value, (), whole, at);
    }
}

/// What can stand somewhere in a `W`. `#[derive(Uxv)]` writes it: a struct is a whole of its own and can stand
/// anywhere, and one with `#[uxv(in = Order)]` only in an `Order`.
///
/// A type with an `impl Uxv` of your own needs one line: `uxv::plain!(Color);`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot stand in `{W}`",
    label = "`{Self}` is in here, and its rules read something else",
    note = "`#[uxv(in = TheWhole)]` says what a struct is a part of. Everything between the two needs it as well",
    note = "a type with an `impl Uxv` of your own needs one line: `uxv::plain!({Self});`"
)]
pub trait Part<W> {
    /// Runs the rules in it that read the whole.
    fn walk(&self, _whole: &W, _at: &mut Check) {}

    /// Collects the rules in it that only a server runs.
    #[doc(hidden)]
    fn serve<'a>(&'a self, _whole: &'a W, _at: &mut Serving<'a>) {}
}

/// Around data that stands in nothing. A struct with `#[uxv(in = …)]` leaves out the rules that read the whole then.
pub struct Alone;

/// What can be read and checked: every type with `#[derive(Uxv)]`, and those that hold one. What reads any data takes
/// `T: uxv::Data`.
pub trait Data: crate::Uxv + Part<Alone> {}

impl<T: crate::Uxv + Part<Alone>> Data for T {}

impl<W, T: Part<W>> Part<W> for Option<T> {
    fn walk(&self, whole: &W, at: &mut Check) {
        if let Some(value) = self {
            value.walk(whole, at);
        }
    }

    fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
        if let Some(value) = self {
            value.serve(whole, at);
        }
    }
}

macro_rules! boxes {
    ($($place:ident)*) => {$(
        impl<W, T: Part<W>> Part<W> for $place<T> {
            fn walk(&self, whole: &W, at: &mut Check) {
                (**self).walk(whole, at);
            }

            fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
                (**self).serve(whole, at);
            }
        }
    )*};
}
boxes!(Box Rc Arc);

fn walk_items<'a, W, T: Part<W> + 'a>(items: impl IntoIterator<Item = &'a T>, whole: &W, at: &mut Check) {
    for (index, item) in items.into_iter().enumerate() {
        at.item(index, |at| item.walk(whole, at));
    }
}

macro_rules! lists {
    ($($list:ident<T $(, $state:ident)?>)*) => {$(
        impl<W, T: Part<W> $(, $state)?> Part<W> for $list<T $(, $state)?> {
            fn walk(&self, whole: &W, at: &mut Check) {
                walk_items(self, whole, at);
            }

            fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
                serve_items(self, whole, at);
            }
        }
    )*};
}
lists!(Vec<T> VecDeque<T> BTreeSet<T> HashSet<T, S>);

impl<W, T: Part<W>, const COUNT: usize> Part<W> for [T; COUNT] {
    fn walk(&self, whole: &W, at: &mut Check) {
        walk_items(self, whole, at);
    }

    fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
        serve_items(self, whole, at);
    }
}

macro_rules! maps {
    ($($map:ident<K, V $(, $state:ident)?>)*) => {$(
        impl<W, K: Key, V: Part<W> $(, $state)?> Part<W> for $map<K, V $(, $state)?> {
            fn walk(&self, whole: &W, at: &mut Check) {
                for (key, value) in self {
                    at.key(key.write_key().into_owned(), |at| value.walk(whole, at));
                }
            }

            fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
                for (key, value) in self {
                    at.key(key.write_key().into_owned(), |at| value.serve(whole, at));
                }
            }
        }
    )*};
}
maps!(BTreeMap<K, V> HashMap<K, V, S>);

macro_rules! tuples {
    ($($($place:tt $name:ident),+;)*) => {$(
        impl<W, $($name: Part<W>),+> Part<W> for ($($name,)+) {
            fn walk(&self, whole: &W, at: &mut Check) {
                $(at.item($place, |at| self.$place.walk(whole, at));)+
            }

            fn serve<'a>(&'a self, whole: &'a W, at: &mut Serving<'a>) {
                $(at.item($place, |at| self.$place.serve(whole, at));)+
            }
        }
    )*};
}
tuples! {
    0 A;
    0 A, 1 B;
    0 A, 1 B, 2 C;
    0 A, 1 B, 2 C, 3 D;
    0 A, 1 B, 2 C, 3 D, 4 E;
    0 A, 1 B, 2 C, 3 D, 4 E, 5 F;
    0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G;
    0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H;
}
