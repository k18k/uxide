//! Names of fields and ways to them that the compiler knows.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use crate::errors::{Issue, Step};

/// The name of a field of `T` with a `V` in it. `#[derive(Uxv)]` makes one for each, in capital letters, so that a
/// slip does not compile:
///
/// ```
/// use uxv::Uxv;
///
/// #[derive(Uxv)]
/// struct SignUp {
///     #[uxv(email, rename = "mail")]
///     email: String,
/// }
///
/// assert_eq!(SignUp::EMAIL.name(), "mail");
/// let errors = SignUp::from_json(r#"{ "mail": "ada" }"#).err().unwrap();
/// assert_eq!(errors.of(SignUp::EMAIL.name()).count(), 1);
/// ```
///
/// From field to field it becomes a [`Path`].
pub struct Field<T, V> {
    name: &'static str,
    of: PhantomData<fn() -> (T, V)>,
}

impl<T, V> Field<T, V> {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Field { name, of: PhantomData }
    }

    /// Its name in JSON.
    pub const fn name(self) -> &'static str {
        self.name
    }

    /// A field of what is in this one: `Order::ADDRESS.then(Address::CITY)`.
    pub fn then<U>(self, next: Field<V::Inside, U>) -> Path<T, U>
    where
        V: Nested,
    {
        Path::from(self).then(next)
    }

    /// An item of this list: `Order::ITEMS.item(1)` is the second one.
    pub fn item(self, index: usize) -> Path<T, V::Item>
    where
        V: List,
    {
        Path::from(self).item(index)
    }

    /// A value of this map.
    pub fn key(self, key: impl Into<String>) -> Path<T, V::Value>
    where
        V: Map,
    {
        Path::from(self).key(key)
    }

    /// A mistake at this field.
    pub fn issue(self, code: impl Into<std::borrow::Cow<'static, str>>) -> Issue {
        Path::from(self).issue(code)
    }
}

impl<T, V> Clone for Field<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for Field<T, V> {}

impl<T, V> PartialEq for Field<T, V> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T, V> Eq for Field<T, V> {}

impl<T, V> fmt::Debug for Field<T, V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name)
    }
}

/// The way from a `T` to a `V` somewhere inside. Every step of it is checked by the compiler:
///
/// ```
/// use uxv::Uxv;
///
/// #[derive(Uxv)]
/// struct Order { items: Vec<Item> }
///
/// #[derive(Uxv)]
/// struct Item { count: u32 }
///
/// let issue = Order::ITEMS.item(1).then(Item::COUNT).issue("sold_out");
/// assert_eq!(issue.to_string(), "items[1].count is refused by the rule `sold_out`");
/// ```
pub struct Path<T, V> {
    steps: Vec<Step>,
    of: PhantomData<fn() -> (T, V)>,
}

impl<T, V> Path<T, V> {
    fn more<U>(mut self, step: Step) -> Path<T, U> {
        self.steps.push(step);
        Path { steps: self.steps, of: PhantomData }
    }

    /// Goes on to a field of the struct here.
    pub fn then<U>(self, next: Field<V::Inside, U>) -> Path<T, U>
    where
        V: Nested,
    {
        self.more(Step::Key(next.name.into()))
    }

    /// Goes on to an item of the list here.
    pub fn item(self, index: usize) -> Path<T, V::Item>
    where
        V: List,
    {
        self.more(Step::At(index))
    }

    /// Goes on to a value of the map here.
    pub fn key(self, key: impl Into<String>) -> Path<T, V::Value>
    where
        V: Map,
    {
        self.more(Step::Key(key.into().into()))
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// A mistake at this place.
    pub fn issue(self, code: impl Into<std::borrow::Cow<'static, str>>) -> Issue {
        Issue { path: self.steps, ..Issue::new(code, None) }
    }
}

impl<T, V> From<Field<T, V>> for Path<T, V> {
    fn from(field: Field<T, V>) -> Self {
        Path { steps: vec![Step::Key(field.name.into())], of: PhantomData }
    }
}

/// Where a rule runs. A rule that asks for it gets the place of its value:
///
/// ```
/// use uxv::{Place, Uxv};
///
/// #[derive(Uxv)]
/// struct Customer {
///     #[uxv(rule = needed)]
///     postcode: Option<String>,
/// }
///
/// /// Every tenth may be without one.
/// fn needed(postcode: &Option<String>, place: &Place) -> bool {
///     postcode.is_some() || (place.index() + 1) % 10 == 0
/// }
///
/// let errors = Vec::<Customer>::from_json(&format!("[{}]", vec!["{}"; 12].join(","))).err().unwrap();
/// assert_eq!(errors.0.len(), 11);
/// assert_eq!(errors.0[8].to_string(), "[8].postcode is refused by the rule `needed`");
/// assert_eq!(errors.0[9].to_string(), "[10].postcode is refused by the rule `needed`");
/// ```
#[derive(Debug, Default)]
pub struct Place {
    pub(crate) steps: Vec<Step>,
    /// How many of the steps lead to the whole that the rule reads.
    pub(crate) whole: usize,
}

impl Place {
    /// The place in the nearest list around it, from 0, and 0 outside of any.
    pub fn index(&self) -> usize {
        indexes(&self.steps).last().unwrap_or(0)
    }

    /// The place in every list between the whole that the rule gets and the value, the outermost first. So
    /// `let [order, line] = place.indexes()[..]` is the way to `whole.orders[order].lines[line]`, also if the whole
    /// stands in a list itself. For a rule without the whole they are from the beginning of the data. A tuple counts
    /// as a list.
    pub fn indexes(&self) -> Vec<usize> {
        indexes(&self.steps[self.whole.min(self.steps.len())..]).collect()
    }

    /// The whole way from the beginning of the data.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// An item of the value of this rule, for a rule of a whole list that points at one of them:
    ///
    /// ```
    /// use uxv::{Issue, Place, Uxv};
    ///
    /// #[derive(Uxv)]
    /// struct Order {
    ///     #[uxv(rule = once)]
    ///     items: Vec<Item>,
    /// }
    ///
    /// #[derive(Uxv)]
    /// struct Item { id: u32 }
    ///
    /// fn once(items: &[Item], place: &Place) -> Result<(), Issue> {
    ///     let twice = (1..items.len()).find(|at| items[..*at].iter().any(|item| item.id == items[*at].id));
    ///     twice.map_or(Ok(()), |at| Err(place.item(at).then(Item::ID).issue("twice")))
    /// }
    ///
    /// let errors = Order::from_json(r#"{ "items": [{ "id": 1 }, { "id": 2 }, { "id": 1 }] }"#).err().unwrap();
    /// assert_eq!(errors.to_string(), "items[2].id is refused by the rule `twice`");
    /// ```
    pub fn item(&self, index: usize) -> Spot {
        Spot(index)
    }
}

fn indexes(steps: &[Step]) -> impl Iterator<Item = usize> {
    steps.iter().filter_map(|step| if let Step::At(index) = step { Some(*index) } else { None })
}

/// An item of the value of a rule. Made by [`Place::item`].
pub struct Spot(usize);

impl Spot {
    /// A field of this item.
    pub fn then<T, V>(self, field: Field<T, V>) -> Path<T, V> {
        Path { steps: vec![Step::At(self.0), Step::Key(field.name.into())], of: PhantomData }
    }

    /// A mistake at the item.
    pub fn issue(self, code: impl Into<std::borrow::Cow<'static, str>>) -> Issue {
        Issue { path: vec![Step::At(self.0)], ..Issue::new(code, None) }
    }
}

/// What has fields, also behind an `Option` or a `Box`. `#[derive(Uxv)]` writes it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no fields to go into",
    note = "in a list, say which item first: `.item(index)`, and in a map `.key(name)`"
)]
pub trait Nested {
    type Inside;
}

#[diagnostic::on_unimplemented(message = "`{Self}` is no list, so it has no `item`")]
pub trait List {
    type Item;
}

#[diagnostic::on_unimplemented(message = "`{Self}` is no map, so it has no `key`")]
pub trait Map {
    type Value;
}

macro_rules! through {
    ($($place:ident)*) => {$(
        impl<T: Nested> Nested for $place<T> {
            type Inside = T::Inside;
        }
        impl<T: List> List for $place<T> {
            type Item = T::Item;
        }
        impl<T: Map> Map for $place<T> {
            type Value = T::Value;
        }
    )*};
}
through!(Option Box Rc Arc);

impl<T> List for Vec<T> {
    type Item = T;
}
impl<T> List for VecDeque<T> {
    type Item = T;
}
impl<T, const COUNT: usize> List for [T; COUNT] {
    type Item = T;
}
impl<K, V> Map for BTreeMap<K, V> {
    type Value = V;
}
impl<K, V, S> Map for HashMap<K, V, S> {
    type Value = V;
}
