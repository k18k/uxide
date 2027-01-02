//! Forms that come from a struct: see [`form`].

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use uxv::made::{List, Nested};
use uxv::{Data, Errors, Field as Name, Issue, Json, Path, Step, Uxv};

use crate::context::{Order, Place, handler_with};
use crate::handles::{Focus, focus_handle};
use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::reactive::{Scope, Signal, batch, effect, on_cleanup, signal, untrack};
use crate::view::{
    Align, Appear, Button, Color, ContentType, Frame, IntoView, Keyboard, Node, Prop, ReturnKey, Row, Text, TextInput,
    View, Weight, frame_methods, frame_number, push_child,
};
use crate::{Checkbox, Select, provide_context, try_use_context};

/// What a field holds while the user changes it. A text stays as it was typed.
enum Value {
    /// Also of a number.
    Text(Signal<String>),
    YesOrNo(Signal<bool>),
    OneOf(Signal<Option<String>>, Vec<String>),
    /// A struct, with its fields.
    Group(Vec<Rc<One>>),
    /// A list that the user can make longer and shorter.
    Many(Many),
    /// What only the app can show, with an element of its own.
    Other(Signal<Json<'static>>),
}

struct Many {
    items: Signal<Vec<Rc<One>>>,
    /// The schema of one item, and the one that has all types.
    of: Json<'static>,
    whole: Rc<Json<'static>>,
    most: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Long,
    Email,
    Url,
    Password,
    Date,
    Whole,
    Number,
}

/// What a text of the app has said about a value, and the value it was about.
type Told = Option<(Json<'static>, String)>;

/// A value of the form: a field, a struct with fields of its own, a list, or an item of one. The whole is one too.
struct One {
    id: u64,
    /// Empty for an item of a list.
    name: String,
    label: String,
    is_needed: bool,
    kind: Kind,
    value: Value,
    /// Whether its mistakes show already: not before the user has left it once.
    is_checked: Signal<bool>,
    error: Signal<Option<String>>,
    told: Signal<Told>,
    focus: Focus,
    /// What it began with, or was filled with.
    before: RefCell<Json<'static>>,
    /// A struct that nobody has written anything into.
    blank: Json<'static>,
    up: Weak<One>,
    me: Signal<Weak<One>>,
    /// The signals of an item, which go with it.
    _scope: RefCell<Option<Scope>>,
}

thread_local! {
    static LAST: Cell<u64> = const { Cell::new(0) };
}

fn number() -> u64 {
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// Whether there is nothing in it that a user could have written.
fn is_empty(json: &Json<'_>) -> bool {
    match json {
        Json::Null | Json::Bool(false) => true,
        Json::Text(text) => text.is_empty(),
        Json::List(all) => all.is_empty(),
        Json::Object(all) => all.iter().all(|(_, json)| is_empty(json)),
        _ => false,
    }
}

impl One {
    /// `around` has the types that this one is inside of: a struct that can contain itself would never end.
    fn new(
        name: &str,
        schema: &Json<'static>,
        whole: &Rc<Json<'static>>,
        is_needed: bool,
        up: Weak<One>,
        around: &[&str],
    ) -> Rc<One> {
        // Behind a reference stands a struct or an enum, and behind `anyOf` what may be missing.
        let (mut of, mut around) = (schema, around.to_vec());
        let mut is_in_itself = false;
        loop {
            let reference = of.get("$ref").and_then(Json::as_text).and_then(|path| path.strip_prefix("#/$defs/"));
            let inner = match reference {
                Some(name) => {
                    is_in_itself |= around.contains(&name);
                    around.push(name);
                    whole.get("$defs").and_then(|all| all.get(name))
                }
                None => match of.get("anyOf").map(Json::items) {
                    Some([one, null]) if null.get("type").and_then(Json::as_text) == Some("null") => Some(one),
                    _ => None,
                },
            };
            match inner {
                Some(inner) => of = inner,
                None => break,
            }
        }
        let text = |key: &str| schema.get(key).or_else(|| of.get(key)).and_then(Json::as_text);
        let usual = schema.get("default").cloned();
        let typed = || {
            let text = usual.as_ref().map(|usual| usual.as_text().map_or_else(|| usual.to_string(), str::to_string));
            Value::Text(signal(text.unwrap_or_default()))
        };
        let group = |me: &Weak<One>| {
            let needed = of.get("required").map(Json::items).unwrap_or_default();
            let fields = of.get("properties").map(Json::entries).unwrap_or_default();
            let fields = fields.iter().map(|(name, field)| {
                let is_needed = needed.iter().any(|needed| needed.as_text() == Some(&**name));
                One::new(name, field, whole, is_needed, me.clone(), &around)
            });
            Value::Group(fields.collect())
        };
        let names = of.get("enum").map(Json::items).unwrap_or_default();
        let one = Rc::new_cyclic(|me| {
            let (kind, value) = match (text("type"), text("format")) {
                _ if !names.is_empty() => {
                    let names = names.iter().filter_map(Json::as_text).map(str::to_string).collect();
                    let usual = usual.as_ref().and_then(Json::as_text).map(str::to_string);
                    (Kind::Text, Value::OneOf(signal(usual), names))
                }
                (Some("string"), Some("email")) => (Kind::Email, typed()),
                (Some("string"), Some("uri")) => (Kind::Url, typed()),
                (Some("string"), Some("password")) => (Kind::Password, typed()),
                (Some("string"), Some("date")) => (Kind::Date, typed()),
                (Some("string"), _) => {
                    let most = schema.get("maxLength").and_then(Json::as_number::<u32>);
                    (if most.is_some_and(|most| most > 200) { Kind::Long } else { Kind::Text }, typed())
                }
                (Some("integer"), _) => (Kind::Whole, typed()),
                (Some("number"), _) => (Kind::Number, typed()),
                (Some("boolean"), _) => {
                    (Kind::Text, Value::YesOrNo(signal(usual.as_ref().and_then(Json::as_bool).unwrap_or(false))))
                }
                (Some("object"), _) if of.get("properties").is_some() && !is_in_itself => (Kind::Text, group(me)),
                (Some("array"), _) if of.get("prefixItems").is_none() => {
                    let most = schema.get("maxItems").or_else(|| of.get("maxItems")).and_then(Json::as_number);
                    let item = of.get("items").cloned().unwrap_or_default();
                    (Kind::Text, Value::Many(Many { items: signal(vec![]), of: item, whole: whole.clone(), most }))
                }
                _ => (Kind::Text, Value::Other(signal(usual.clone().unwrap_or_default()))),
            };
            let blank = match &value {
                Value::Group(fields) => untrack(|| object(fields)),
                _ => Json::Null,
            };
            One {
                id: number(),
                name: name.to_string(),
                label: text("title").map_or_else(|| words(name), str::to_string),
                is_needed,
                kind,
                value,
                is_checked: signal(false),
                error: signal(None),
                told: signal(None),
                focus: focus_handle(),
                before: RefCell::default(),
                blank,
                up,
                me: signal(me.clone()),
                _scope: RefCell::default(),
            }
        });
        if let (Value::Group(_) | Value::Many(_), Some(usual)) = (&one.value, &usual) {
            one.set(usual);
        }
        one.before.replace(untrack(|| one.json()));
        one
    }

    /// One more item for this list.
    fn item(&self, many: &Many, json: Option<&Json<'_>>) -> Rc<One> {
        let is_null = |one: &Json<'_>| one.get("type").and_then(Json::as_text) == Some("null");
        let may_be_missing = many.of.get("anyOf").is_some_and(|all| all.items().iter().any(is_null));
        let up = self.me.get_untracked();
        let (one, scope) = Scope::run(|| One::new("", &many.of, &many.whole, !may_be_missing, up, &[]));
        one._scope.replace(Some(scope));
        if let Some(json) = json {
            one.set(json);
            one.before.replace(untrack(|| one.json()));
        }
        one
    }

    /// The value as JSON, and `null` if there is none. Reactive.
    fn json(&self) -> Json<'static> {
        match &self.value {
            Value::Text(text) => text.with(|text| self.read(text)),
            Value::YesOrNo(on) => on.get().into(),
            Value::OneOf(picked, _) => picked.get().map_or(Json::Null, Json::from),
            Value::Group(fields) => {
                let json = object(fields);
                // An address that may be missing is missing while nobody has written into it.
                if !self.is_needed && (json == self.blank || is_empty(&json)) { Json::Null } else { json }
            }
            Value::Many(many) => {
                let all: Vec<_> = many.items.get().iter().map(|one| one.json()).collect();
                if !self.is_needed && all.is_empty() { Json::Null } else { Json::List(all) }
            }
            Value::Other(json) => json.get(),
        }
    }

    fn read(&self, text: &str) -> Json<'static> {
        match self.kind {
            Kind::Whole | Kind::Number => {
                // Many keyboards have a comma where others have a point, and people copy numbers with spaces.
                let number: String = text.chars().filter(|char| !char.is_whitespace()).collect();
                let number = number.replace(',', ".");
                let number = number.strip_prefix('+').unwrap_or(&number);
                match Json::parse(number) {
                    _ if number.is_empty() => Json::Null,
                    Ok(Json::Number(number)) => Json::Number(number.into_owned().into()),
                    _ => text.to_string().into(),
                }
            }
            // Keyboards like to put a space behind a word.
            Kind::Email | Kind::Url | Kind::Date if text.trim().is_empty() && !self.is_needed => Json::Null,
            Kind::Email | Kind::Url | Kind::Date => text.trim().to_string().into(),
            _ if text.is_empty() && !self.is_needed => Json::Null,
            _ => text.to_string().into(),
        }
    }

    fn set(&self, json: &Json<'_>) {
        match &self.value {
            Value::Text(text) => text.set(match json {
                Json::Null => String::new(),
                json => json.as_text().map_or_else(|| json.to_string(), str::to_string),
            }),
            Value::YesOrNo(on) => on.set(json.as_bool().unwrap_or(false)),
            Value::OneOf(picked, _) => picked.set(json.as_text().map(str::to_string)),
            Value::Group(fields) => {
                batch(|| fields.iter().for_each(|one| one.set(json.get(&one.name).unwrap_or(&Json::Null))));
            }
            Value::Many(many) => batch(|| {
                // The first ones stay the same items, so that the cursor stays where it is.
                let before = many.items.get_untracked();
                let all = json.items().iter().enumerate().map(|(index, json)| match before.get(index) {
                    Some(one) => {
                        one.set(json);
                        one.clone()
                    }
                    None => self.item(many, Some(json)),
                });
                many.items.set(all.collect());
            }),
            Value::Other(other) => other.set(json.clone().into_owned()),
        }
    }

    /// Like `set`, but what the user has changed already stays.
    fn fill(&self, json: &Json<'_>) {
        if let Value::Group(fields) = &self.value {
            fields.iter().for_each(|one| one.fill(json.get(&one.name).unwrap_or(&Json::Null)));
        } else if untrack(|| self.json()) == *self.before.borrow() {
            self.set(json);
            self.before.replace(untrack(|| self.json()));
        }
    }

    /// Reads all of it, so that whoever asks hears of every change.
    fn is_changed(&self) -> bool {
        match &self.value {
            Value::Group(fields) => fields.iter().filter(|one| one.is_changed()).count() > 0,
            _ => self.json() != *self.before.borrow(),
        }
    }

    /// What is directly in it. Reactive.
    fn inside(&self) -> Vec<Rc<One>> {
        match &self.value {
            Value::Group(fields) => fields.clone(),
            Value::Many(many) => many.items.get(),
            _ => Vec::new(),
        }
    }

    /// Everything in it, in order, and itself first. Reactive.
    fn all(self: &Rc<Self>) -> Vec<Rc<One>> {
        let mut all = vec![self.clone()];
        for one in self.inside() {
            all.extend(one.all());
        }
        all
    }

    /// The list that this is an item of, and its place in there. Reactive.
    fn in_list(&self) -> Option<(Rc<One>, usize)> {
        let list = self.up.upgrade()?;
        let Value::Many(many) = &list.value else { return None };
        let at = many.items.with(|all| all.iter().position(|one| one.id == self.id))?;
        Some((list, at))
    }

    /// What stands above it: an item has the name of its list and its number. Reactive.
    fn title(&self) -> String {
        match self.in_list() {
            Some((list, at)) => format!("{} {}", list.label, at + 1),
            None => self.label.clone(),
        }
    }

    /// Its title with those around it: `Lines 2, Count`.
    fn way(&self) -> String {
        let up = self.in_list().map_or_else(|| self.up.upgrade(), |(list, _)| list.up.upgrade());
        match up.filter(|up| up.up.upgrade().is_some()) {
            Some(up) => format!("{}, {}", up.way(), self.title()),
            None => self.title(),
        }
    }

    fn path(&self) -> Vec<Step> {
        let Some(up) = self.up.upgrade() else { return Vec::new() };
        let mut path = up.path();
        path.push(match self.in_list() {
            Some((_, at)) => Step::At(at),
            None => Step::Key(self.name.clone().into()),
        });
        path
    }
}

/// What is not there is left out.
fn object(fields: &[Rc<One>]) -> Json<'static> {
    let all = fields.iter().map(|one| (one.name.clone().into(), one.json()));
    Json::Object(all.filter(|(_, json): &(Cow<'static, str>, _)| *json != Json::Null).collect())
}

/// `first_name` and `firstName` become `First name`.
fn words(name: &str) -> String {
    let mut words = String::new();
    let mut before = ' ';
    for char in name.chars() {
        match char {
            '_' | '-' => words.push(' '),
            char if words.is_empty() => words.extend(char.to_uppercase()),
            char if char.is_uppercase() && before.is_lowercase() => {
                words.push(' ');
                words.extend(char.to_lowercase());
            }
            char => words.push(char),
        }
        before = char;
    }
    words
}

/// What the app says about a mistake, or `None` for the words of Uxide.
type Say = Rc<dyn Fn(&Issue) -> Option<String>>;

thread_local! {
    static SAY: RefCell<Option<Say>> = const { RefCell::new(None) };
}

/// What forms say about a mistake, in the language of the app or in other words. `None` leaves it to Uxide, which
/// says it in English. Call it once, when the app starts:
///
/// ```
/// use uxide::prelude::*;
///
/// set_form_words(|issue| {
///     let limit = issue.limit.as_deref().unwrap_or_default();
///     Some(match &*issue.code {
///         "required" => "To pole jest wymagane".into(),
///         "minLength" if limit != "1" => format!("Co najmniej {limit} znaków"),
///         "accepted" => "Bez zgody nie możemy założyć konta".into(),
///         _ => return None,
///     })
/// });
/// ```
///
/// The codes are those of [uxv](https://docs.rs/uxv), and the name of the function for a `rule` of your own. `add` and
/// `remove` are the buttons of a list; `issue.path` says of which one.
pub fn set_form_words(say: impl Fn(&Issue) -> Option<String> + 'static) {
    SAY.set(Some(Rc::new(say)));
}

/// A word of the form itself, such as on a button.
fn word(code: &'static str, usual: &str, one: &One) -> String {
    let issue = Issue { path: one.path(), ..Issue::new(code, None) };
    SAY.with_borrow(Clone::clone).and_then(|say| say(&issue)).unwrap_or_else(|| usual.to_string())
}

struct Inner {
    root: Rc<One>,
    /// What is wrong with the whole, or with a field that is not on the screen.
    whole: Signal<Option<String>>,
    /// The fields on the screen, and where they are.
    shown: RefCell<Vec<(Place, Rc<One>)>>,
    submit: RefCell<Option<Rc<dyn Fn()>>>,
    is_running: Signal<bool>,
}

/// What is wrong, by the number of the field.
type Wrong = HashMap<u64, String>;

/// The same with the fields themselves.
type Found = HashMap<u64, (Rc<One>, String)>;

/// The form as it was when it went to a server: an answer is about that, also if the user has gone on since.
struct Sent {
    lists: HashMap<u64, Vec<Rc<One>>>,
    values: HashMap<u64, Json<'static>>,
}

impl Inner {
    /// Goes along the way as far as there is something, and says how many steps are left.
    fn find(&self, from: Option<Rc<One>>, steps: &[Step], sent: Option<&Sent>) -> (Rc<One>, usize) {
        let mut one = from.unwrap_or_else(|| self.root.clone());
        for (done, step) in steps.iter().enumerate() {
            let next = match (&one.value, step) {
                (Value::Group(fields), Step::Key(name)) => fields.iter().find(|one| one.name == *name).cloned(),
                (Value::Many(many), Step::At(at)) => match sent.and_then(|sent| sent.lists.get(&one.id)) {
                    Some(items) => items.get(*at).cloned(),
                    None => many.items.with_untracked(|all| all.get(*at).cloned()),
                },
                _ => None,
            };
            match next {
                Some(next) => one = next,
                None => return (one, steps.len() - done),
            }
        }
        (one, 0)
    }

    fn spot(&self, spot: &Spot) -> Option<(Rc<One>, usize)> {
        let from = match spot.from {
            Some(item) if !item.is_alive() => return None,
            Some(item) => Some(item.get_untracked().upgrade()?),
            None => None,
        };
        Some(self.find(from, &spot.steps, None))
    }

    /// `None` if that is an item which is no longer there.
    fn exactly(&self, spot: &Spot) -> Option<Rc<One>> {
        let (one, left) = self.spot(spot)?;
        if let Some(Step::Key(name)) = spot.steps.iter().rev().take(left).next_back() {
            let way = untrack(|| one.way());
            panic!("a form does not know `{name}` in `{way}`: set `{way}` as a whole, with an element of yours");
        }
        (left == 0).then_some(one)
    }

    fn say(&self, issue: &Issue, one: &One) -> String {
        if let Some(own) = SAY.with_borrow(Clone::clone).and_then(|say| say(issue)) {
            return own;
        }
        // A rule that knows more than others.
        if let Some(text) = &issue.text {
            return text.to_string();
        }
        let limit = issue.limit.as_deref().unwrap_or_default();
        match &*issue.code {
            "required" | "type" | "enum" if matches!(one.value, Value::OneOf(..)) => "Choose one".into(),
            "required" => "Fill this in".into(),
            "minItems" if matches!(one.value, Value::Many(_)) => format!("Add at least {limit}"),
            "minLength" | "minItems" if limit == "1" => "Fill this in".into(),
            "minLength" => format!("Use at least {limit} characters"),
            "maxLength" => format!("Use at most {limit} characters"),
            "minimum" => format!("It has to be at least {limit}"),
            "maximum" => format!("It can be at most {limit}"),
            "minItems" => format!("Add at least {limit}"),
            "maxItems" => format!("There can be at most {limit}"),
            "type" if untrack(|| one.json()).is_null() => "Fill this in".into(),
            "type" if limit == "integer" => "Write a whole number".into(),
            "type" if limit == "number" => "Write a number".into(),
            "enum" => "Choose one".into(),
            "format" => match limit {
                "email" => "Write an address such as ada@example.com".into(),
                "url" => "Write a whole address, with https://".into(),
                "date" => "Write a date such as 2027-01-31".into(),
                _ => "This does not look right".into(),
            },
            "same" => {
                let around = one.up.upgrade().map(|up| up.inside()).unwrap_or_default();
                let other = around.iter().find(|one| one.name == limit).map_or(limit, |one| &one.label);
                format!("It is not the same as “{other}”")
            }
            _ => "This is not right".into(),
        }
    }

    /// The first mistake of each field, and of the whole.
    fn sorted(&self, errors: &Errors, sent: Option<&Sent>) -> (Found, Option<String>) {
        let (mut wrong, mut whole) = (HashMap::new(), None);
        for issue in &errors.0 {
            let (one, _) = self.find(None, &issue.path, sent);
            if one.id == self.root.id {
                whole.get_or_insert_with(|| self.say(issue, &one));
            } else {
                wrong.entry(one.id).or_insert_with(|| (one.clone(), self.say(issue, &one)));
            }
        }
        (wrong, whole)
    }

    /// Looks at everything again, and shows it at the fields that are checked. Returns what is wrong with each.
    fn look<T: Data>(&self) -> (Option<T>, Wrong, Option<String>) {
        let (value, (wrong, whole)) = match T::from_value(self.root.json()) {
            Ok(value) => (Some(value), (HashMap::new(), None)),
            Err(errors) => (None, self.sorted(&errors, None)),
        };
        let mut wrong: Wrong = wrong.into_iter().map(|(id, (_, text))| (id, text)).collect();
        for one in self.root.all().iter().skip(1) {
            if let Some((about, text)) = one.told.get()
                && about == one.json()
            {
                wrong.insert(one.id, text);
            }
            let shown = wrong.get(&one.id).cloned().filter(|_| one.is_checked.get());
            if one.error.with_untracked(|error| *error != shown) {
                one.error.set(shown);
            }
        }
        (value, wrong, whole)
    }

    /// Notes that it is on the screen, until the element goes.
    fn show(self: &Rc<Self>, one: &Rc<One>) {
        let place = try_use_context::<Order>().unwrap_or_default().place();
        self.shown.borrow_mut().push((place.clone(), one.clone()));
        let inner = self.clone();
        on_cleanup(move || {
            let mut shown = inner.shown.borrow_mut();
            let gone = shown.iter().position(|(own, _)| Rc::ptr_eq(own, &place)).map(|at| shown.remove(at));
            drop(shown);
            drop(gone);
        });
    }

    /// The fields on the screen from top to bottom.
    fn in_order(&self) -> Vec<Rc<One>> {
        let mut all = self.shown.borrow().clone();
        all.sort_by(|(a, _), (b, _)| a.cmp(b));
        all.into_iter().map(|(_, one)| one).collect()
    }

    /// Takes the user to the first field that is wrong, and says it at the button too where no cursor can go: into a
    /// list or a checkbox, or to what is not on the screen. Or it would be a button that does nothing.
    fn point(&self, wrong: &Wrong, whole: Option<String>) {
        let all = self.in_order();
        let first = all.iter().find(|one| wrong.contains_key(&one.id));
        let text = match first {
            Some(one) if matches!(one.value, Value::Text(_)) => {
                one.focus.take();
                None
            }
            _ => {
                let rest = untrack(|| self.root.all());
                let first = all.iter().chain(&rest).find(|one| wrong.contains_key(&one.id));
                first.map(|one| format!("{}: {}", untrack(|| one.way()), wrong[&one.id]))
            }
        };
        self.whole.set(whole.or(text));
    }

    fn sent(&self) -> Sent {
        untrack(|| {
            let all = self.root.all();
            let list = |one: &Rc<One>| matches!(one.value, Value::Many(_)).then(|| (one.id, one.inside()));
            Sent {
                lists: all.iter().filter_map(list).collect(),
                values: all.iter().map(|one| (one.id, one.json())).collect(),
            }
        })
    }

    fn refuse(&self, errors: &Errors, sent: Option<&Sent>) {
        let (wrong, whole) = self.sorted(errors, sent);
        batch(|| {
            for (one, text) in wrong.values() {
                // An item that the user has removed in the meantime.
                if one.told.is_alive() {
                    let about = sent.and_then(|sent| sent.values.get(&one.id).cloned());
                    one.told.set(Some((about.unwrap_or_else(|| untrack(|| one.json())), text.clone())));
                    one.is_checked.set(true);
                }
            }
        });
        self.point(&wrong.into_iter().map(|(id, (_, text))| (id, text)).collect(), whole);
    }

    /// The way to a mistake begins with the name of the argument there: `order.lines[0].count`.
    fn without_argument(&self, errors: Errors) -> Errors {
        let is_known = |path: &[Step]| !path.is_empty() && self.find(None, path, None).0.id != self.root.id;
        Errors(
            errors
                .0
                .into_iter()
                .map(|issue| {
                    let rest = issue.path.get(1..).unwrap_or_default().to_vec();
                    if is_known(&rest) || !is_known(&issue.path) { Issue { path: rest, ..issue } } else { issue }
                })
                .collect(),
        )
    }
}

/// Where something is in a form: from an item or from the whole.
#[doc(hidden)]
pub struct Spot {
    from: Option<Signal<Weak<One>>>,
    steps: Vec<Step>,
}

/// A field of a form of `T`: `Order::NOTE`, one further inside, `Order::ADDRESS.then(Address::CITY)`, or one of an
/// item of a list, `line.then(Line::COUNT)`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no field of `{T}`",
    note = "a field of the struct is `Order::NOTE`, one further inside `Order::ADDRESS.then(Address::CITY)`, and one of an item from `form.items(…)` is `line.then(Line::COUNT)`"
)]
pub trait InForm<T> {
    type Value;
    #[doc(hidden)]
    fn spot(self) -> Spot;
}

impl<T, V> InForm<T> for Name<T, V> {
    type Value = V;

    fn spot(self) -> Spot {
        Path::from(self).spot()
    }
}

impl<T, V> InForm<T> for Path<T, V> {
    type Value = V;

    fn spot(self) -> Spot {
        Spot { from: None, steps: self.steps().to_vec() }
    }
}

/// An item of a list in a form, from [`FormOf::items`]. Copy it freely. It stays the same item when others come and
/// go, so it is also its own `key`.
pub struct FormItem<T, V> {
    id: u64,
    one: Signal<Weak<One>>,
    of: PhantomData<fn() -> (T, V)>,
}

impl<T, V> Clone for FormItem<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for FormItem<T, V> {}

impl<T, V> PartialEq for FormItem<T, V> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T, V> Eq for FormItem<T, V> {}

impl<T, V> Hash for FormItem<T, V> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T: Data + 'static, V> FormItem<T, V> {
    /// A field of this item: `line.then(Line::COUNT)`.
    pub fn then<U>(self, field: Name<V::Inside, U>) -> FormItemField<T, U>
    where
        V: Nested,
    {
        let spot = Spot { from: Some(self.one), steps: vec![Step::Key(field.name().into())] };
        FormItemField { spot, of: PhantomData }
    }

    /// Takes it out of its list. The others keep what is in them.
    pub fn remove(self) {
        if !self.one.is_alive() {
            return;
        }
        let Some(one) = self.one.get_untracked().upgrade() else { return };
        let Some((list, _)) = untrack(|| one.in_list()) else { return };
        if let Value::Many(many) = &list.value {
            let rest = many.items.get_untracked().into_iter().filter(|other| other.id != one.id).collect();
            many.items.set(rest);
        }
    }
}

impl<T, V> InForm<T> for FormItem<T, V> {
    type Value = V;

    fn spot(self) -> Spot {
        Spot { from: Some(self.one), steps: Vec::new() }
    }
}

/// A field of an item, from [`FormItem::then`].
pub struct FormItemField<T, V> {
    spot: Spot,
    of: PhantomData<fn() -> (T, V)>,
}

impl<T, V> FormItemField<T, V> {
    /// Goes on to a field of the struct here.
    pub fn then<U>(mut self, field: Name<V::Inside, U>) -> FormItemField<T, U>
    where
        V: Nested,
    {
        self.spot.steps.push(Step::Key(field.name().into()));
        FormItemField { spot: self.spot, of: PhantomData }
    }
}

impl<T, V> InForm<T> for FormItemField<T, V> {
    type Value = V;

    fn spot(self) -> Spot {
        self.spot
    }
}

/// One field or several of a struct, for [`FormOf::check`]: `SignUp::EMAIL` or `(SignUp::EMAIL, SignUp::AGE)`.
#[diagnostic::on_unimplemented(
    message = "expected a field of `{T}`, or several in parentheses",
    note = "write `form.check((SignUp::EMAIL, SignUp::AGE))`, with up to twelve"
)]
pub trait Names<T> {
    #[doc(hidden)]
    fn spots(self) -> Vec<Spot>;
}

macro_rules! one_name {
    ($($way:ident)*) => {$(
        impl<T, V> Names<T> for $way<T, V> {
            fn spots(self) -> Vec<Spot> {
                vec![self.spot()]
            }
        }
    )*};
}
one_name!(Name Path FormItem FormItemField);

macro_rules! names {
    ($($($name:ident)+;)*) => {$(
        impl<T, $($name: InForm<T>),+> Names<T> for ($($name,)+) {
            #[allow(non_snake_case)]
            fn spots(self) -> Vec<Spot> {
                let ($($name,)+) = self;
                vec![$($name.spot()),+]
            }
        }
    )*};
}
names! {
    A;
    A B;
    A B C;
    A B C D;
    A B C D E;
    A B C D E F;
    A B C D E F G;
    A B C D E F G H;
    A B C D E F G H I;
    A B C D E F G H I J;
    A B C D E F G H I J K;
    A B C D E F G H I J K L;
}

/// A form of a struct with `#[derive(Uxv)]`: what its fields hold, and what is wrong with them. Made by [`form`].
pub struct FormOf<T> {
    inner: Signal<Rc<Inner>>,
    of: PhantomData<fn() -> T>,
}

impl<T> Clone for FormOf<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for FormOf<T> {}

/// A form for a struct. Its fields, their keyboards, their rules and what is said about mistakes come from there:
///
/// ```
/// use uxide::prelude::*;
/// use uxv::Uxv;
///
/// #[derive(Uxv, Clone)]
/// struct SignUp {
///     #[uxv(email, label = "E-mail")]
///     email: String,
///     #[uxv(password, min = 8)]
///     password: String,
///     #[uxv(min = 18)]
///     age: Option<u8>,
/// }
///
/// #[component]
/// fn Join(joined: Signal<Option<String>>) -> impl IntoView {
///     let form = form::<SignUp>();
///     ux! { Form { form: form, on_submit: move |data: SignUp| joined.set(Some(data.email)), "Join" } }
/// }
///
/// let joined = signal(None);
/// let app = uxide::headless::Headless::mount(move || ux! { Join { joined: joined } });
/// app.type_text("E-mail", "ada@example.com");
/// app.type_text("Password", "secret");
/// app.click("Join");
/// assert!(app.texts().contains(&"Use at least 8 characters".to_string()));
/// assert_eq!(app.focused().as_deref(), Some("Password"));
///
/// app.type_text("Password", "a long secret");
/// app.click("Join");
/// assert_eq!(joined.get().as_deref(), Some("ada@example.com"));
/// ```
///
/// For a layout of your own, put a [`Field`] where each should be.
#[track_caller]
pub fn form<T: Data + 'static>() -> FormOf<T> {
    let schema = Rc::new(T::json_schema());
    let inner = Rc::new(Inner {
        root: One::new("", &schema, &schema, true, Weak::new(), &[]),
        whole: signal(None),
        shown: RefCell::default(),
        submit: RefCell::default(),
        is_running: signal(false),
    });
    let form = FormOf { inner: signal(inner.clone()), of: PhantomData };
    provide_context(form);
    if try_use_context::<Order>().is_none() {
        provide_context(Order::default());
    }
    effect(move || {
        // Until the user has left a field, there is nothing to show.
        if inner.root.all().iter().any(|one| one.is_checked.get()) {
            inner.look::<T>();
        }
    });
    form
}

impl<T: Data + 'static> FormOf<T> {
    fn inner(&self) -> Rc<Inner> {
        self.inner.get_untracked()
    }

    fn one(&self, field: impl InForm<T>) -> Option<Rc<One>> {
        self.inner().exactly(&field.spot())
    }

    /// What is in it now, if nothing is wrong. Reactive, and shows no mistakes.
    pub fn value(&self) -> Result<T, Errors> {
        T::from_value(self.inner().root.json())
    }

    /// What a field holds, or `None` if that does not fit. Reactive.
    pub fn get<V: Data>(&self, field: impl InForm<T, Value = V>) -> Option<V> {
        let json = self.one(field)?.json();
        if json == Json::Null { V::missing() } else { V::from_value(json).ok() }
    }

    /// Changes a field, as if the user had done it. This is how an element of your own takes part.
    pub fn set<V: Uxv>(&self, field: impl InForm<T, Value = V>, value: V) {
        let text = value.to_json();
        if let Some(one) = self.one(field) {
            one.set(&Json::parse(&text).unwrap_or_default());
        }
    }

    /// The items of a list, to lay them out in a loop. Reactive.
    ///
    /// ```
    /// use uxide::prelude::*;
    /// use uxv::Uxv;
    ///
    /// #[derive(Uxv)]
    /// struct Order { #[uxv(min = 1)] lines: Vec<Line> }
    ///
    /// #[derive(Uxv)]
    /// struct Line { product: String, count: u32 }
    ///
    /// #[component]
    /// fn Cart(sent: Signal<usize>) -> impl IntoView {
    ///     let form = form::<Order>();
    ///     ux! {
    ///         Form {
    ///             form: form,
    ///             on_submit: move |order: Order| sent.set(order.lines.len()),
    ///             for line in form.items(Order::LINES) {
    ///                 key: line,
    ///                 Row {
    ///                     Field { of: line.then(Line::PRODUCT), grow: 1 }
    ///                     Field { of: line.then(Line::COUNT), width: 80 }
    ///                     Button { on_click: move || line.remove(), "Remove" }
    ///                 }
    ///             }
    ///             Button { on_click: move || form.add(Order::LINES), "Add a line" }
    ///             "Order"
    ///         }
    ///     }
    /// }
    /// # let sent = signal(0);
    /// # let app = uxide::headless::Headless::mount(move || ux! { Cart { sent: sent } });
    /// # app.click("Order");
    /// # assert!(app.texts().contains(&"Lines: Add at least 1".to_string()), "{:?}", app.texts());
    /// # app.click("Add a line");
    /// # app.type_text("Product", "Tea");
    /// # app.type_text("Count", "2");
    /// # app.click("Order");
    /// # assert_eq!(sent.get(), 1);
    /// ```
    pub fn items<V: List>(&self, list: impl InForm<T, Value = V>) -> Vec<FormItem<T, V::Item>> {
        let Some(one) = self.one(list) else { return Vec::new() };
        let item = |one: Rc<One>| FormItem { id: one.id, one: one.me, of: PhantomData };
        one.inside().into_iter().map(item).collect()
    }

    /// Adds an empty item to the end of a list, and puts the cursor into it.
    pub fn add<V: List>(&self, list: impl InForm<T, Value = V>) {
        let Some(list) = self.one(list) else { return };
        let Value::Many(many) = &list.value else { return };
        let one = list.item(many, None);
        many.items.update(|all| all.push(one.clone()));
        // Not before the form is on the screen: nobody wants a keyboard that opens by itself.
        let shown = self.inner().in_order();
        let inside = untrack(|| one.all());
        let is_new_text =
            |own: &&Rc<One>| matches!(own.value, Value::Text(_)) && inside.iter().any(|one| one.id == own.id);
        if let Some(first) = shown.iter().find(is_new_text) {
            first.focus.take();
        }
    }

    /// Puts data into the fields, such as what a server has. What the user has changed already stays. A list counts as
    /// one field.
    pub fn fill(&self, data: T) {
        let text = data.to_json();
        let all = Json::parse(&text).unwrap_or_default();
        batch(|| self.inner().root.fill(&all));
    }

    /// Whether the user has changed something. Reactive.
    pub fn is_changed(&self) -> bool {
        self.inner().root.is_changed()
    }

    /// Whether the data is on its way to the procedure in `on_submit`, as a signal. The button of the form is off by
    /// itself then; this is for one of your own: `disabled: form.is_running()`.
    pub fn is_running(&self) -> Signal<bool> {
        self.inner().is_running
    }

    /// Checks only these fields, with all that is in them, and shows what is wrong, for a form in steps:
    /// `if form.check((SignUp::EMAIL, SignUp::AGE)) { step.set(2) }`.
    pub fn check(&self, fields: impl Names<T>) -> bool {
        let inner = self.inner();
        let ones = fields.spots().iter().filter_map(|spot| inner.exactly(spot)).collect::<Vec<_>>();
        let all: Vec<Rc<One>> = untrack(|| ones.iter().flat_map(One::all).collect());
        batch(|| all.iter().for_each(|one| one.is_checked.set(true)));
        let (_, wrong, _) = untrack(|| inner.look::<T>());
        let wrong: Wrong = wrong.into_iter().filter(|(id, _)| all.iter().any(|one| one.id == *id)).collect();
        if !wrong.is_empty() {
            inner.point(&wrong, None);
        }
        wrong.is_empty()
    }

    /// Shows a mistake at a field that only a server can know, such as a name that is taken. It goes when the user
    /// changes the field.
    pub fn fail(&self, field: impl InForm<T>, text: impl std::fmt::Display) {
        let inner = self.inner();
        let Some((one, _)) = inner.spot(&field.spot()) else { return };
        let (about, text) = (untrack(|| one.json()), text.to_string());
        batch(|| {
            one.told.set(Some((about, text.clone())));
            one.is_checked.set(true);
        });
        let whole = inner.whole.get_untracked();
        inner.point(&HashMap::from([(one.id, text)]), whole);
    }

    /// Shows a mistake that belongs to no field, such as "No connection". It goes with the next try.
    pub fn fail_all(&self, text: impl std::fmt::Display) {
        self.inner().whole.set(Some(text.to_string()));
    }

    /// Shows what a server has found with the same struct, each at its field. With a procedure in `on_submit` this
    /// happens by itself.
    pub fn refuse(&self, errors: &Errors) {
        self.inner().refuse(errors, None);
    }

    /// Checks everything and runs `on_submit` if nothing is wrong, like the button of the form.
    pub fn submit(&self) {
        let submit = self.inner().submit.borrow().clone();
        if let Some(submit) = submit {
            submit();
        }
    }

    /// The data, or `None` after the user has been shown what is wrong.
    fn finish(&self) -> Option<T> {
        let inner = self.inner();
        batch(|| {
            inner.whole.set(None);
            for one in untrack(|| inner.root.all()) {
                one.told.set(None);
                one.is_checked.set(true);
            }
        });
        let (value, wrong, whole) = untrack(|| inner.look::<T>());
        if value.is_none() {
            inner.point(&wrong, whole);
        }
        value
    }
}

/// Why a server has not taken the data.
#[doc(hidden)]
pub enum Refused {
    Fields(Errors),
    Other(String),
}

/// What `on_submit` returns: nothing, or the call of a procedure.
#[diagnostic::on_unimplemented(
    message = "`on_submit` can do nothing with `{Self}`",
    note = "give it a procedure, `on_submit: api::orders::place`, or a closure that returns nothing: end it with `;`"
)]
pub trait Submitted {
    type Answer: 'static;
    #[doc(hidden)]
    const IS_SENT: bool;
    #[doc(hidden)]
    fn send(self, done: impl FnOnce(Result<Self::Answer, Refused>) + 'static);
}

/// The answer of a closure that sends nothing.
#[doc(hidden)]
pub enum NoAnswer {}

impl Submitted for () {
    type Answer = NoAnswer;
    const IS_SENT: bool = false;

    fn send(self, _: impl FnOnce(Result<NoAnswer, Refused>) + 'static) {}
}

/// What `on_done` can get.
#[diagnostic::on_unimplemented(
    message = "`on_done` needs a procedure in `on_submit`",
    note = "`on_submit: api::orders::place` sends the data, and `on_done` gets the answer. A closure that sends nothing has none"
)]
pub trait Answered {}

impl<A: Uxv> Answered for A {}

type Done<A> = Box<dyn FnOnce(Result<A, Refused>)>;

/// The fields of a [`form`] and its button, whose text is inside. Without a [`Field`] in it, it shows all of them.
///
/// ```
/// use uxide::prelude::*;
/// use uxv::Uxv;
///
/// #[derive(Uxv)]
/// struct Address {
///     #[uxv(min = 1)]
///     street: String,
///     #[uxv(min = 1)]
///     city: String,
///     zip: Option<String>,
/// }
///
/// #[component]
/// fn Delivery() -> impl IntoView {
///     let form = form::<Address>();
///     let save = move |address: Address| alert("Saved", &address.city);
///     ux! {
///         Form {
///             form: form,
///             on_submit: save,
///             Field { of: Address::STREET }
///             Row { gap: 12, Field { of: Address::ZIP, width: 100 } Field { of: Address::CITY, grow: 1 } }
///             "Save"
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Delivery);
/// # app.click("Save");
/// # assert_eq!(app.texts().iter().filter(|text| *text == "Fill this in").count(), 2);
/// ```
///
/// The button can always be pressed. If something is wrong, it says so at the field and puts the cursor there.
///
/// A procedure of [a server in Rust](crate::rpc) can stand in `on_submit` by itself. Then the button is off while the
/// data is on its way, what the server refuses stands at its field, and `on_done` gets the answer:
/// `Form { form: form, on_submit: api::orders::place, on_done: |order| go(format!("/orders/{}", order.id)), "Order" }`.
pub struct Form<T, A> {
    form: Option<FormOf<T>>,
    #[allow(clippy::type_complexity)]
    on_submit: Option<Rc<dyn Fn((T, Done<A>))>>,
    is_sent: bool,
    on_done: Option<Rc<dyn Fn(A)>>,
    button: Option<Prop<String>>,
    disabled: Prop<bool>,
    children: Vec<Node>,
    gap: f64,
    frame: Frame,
}

impl<T: Data + 'static, A: 'static> Default for Form<T, A> {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Data + 'static, A: 'static> Form<T, A> {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Form {
            form: None,
            on_submit: None,
            is_sent: false,
            on_done: None,
            button: None,
            disabled: Prop::Static(false),
            children: Vec::new(),
            gap: 16.0,
            frame: Frame::here(),
        }
    }

    /// What [`form`] has made.
    pub fn form(mut self, form: FormOf<T>) -> Self {
        self.form = Some(form);
        self
    }

    /// Runs with the data when nothing is wrong with it: a closure, or a procedure of the server.
    #[track_caller]
    pub fn on_submit<S: Submitted<Answer = A>>(mut self, submit: impl Fn(T) -> S + 'static) -> Self {
        self.on_submit =
            Some(Rc::new(handler_with("on_submit", move |(data, done): (T, Done<A>)| submit(data).send(done))));
        self.is_sent = S::IS_SENT;
        self
    }

    /// Runs with the answer of the procedure in `on_submit`.
    #[track_caller]
    pub fn on_done(mut self, done: impl Fn(A) + 'static) -> Self
    where
        A: Answered,
    {
        self.on_done = Some(Rc::new(handler_with("on_done", done)));
        self
    }

    /// Whether the button does not react now, while the data is on its way: `move || join.pending()`. Not for
    /// mistakes: the button shows them.
    pub fn disabled<M>(mut self, disabled: impl IntoProp<bool, M>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn disabled_with(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Prop::Dynamic(Rc::new(disabled));
        self
    }

    /// What the button says. In `ux!`, a text in quotes. Without one there is no button: call
    /// [`submit`](FormOf::submit).
    pub fn text<M>(mut self, text: impl IntoProp<String, M>) -> Self {
        self.button = Some(text.into_prop());
        self
    }

    #[doc(hidden)]
    pub fn text_with<S: Into<String>>(mut self, text: impl Fn() -> S + 'static) -> Self {
        self.button = Some(Prop::Dynamic(Rc::new(move || text().into())));
        self
    }

    /// The space between the fields, in points; 16 unless set.
    pub fn gap(mut self, points: impl Into<f64>) -> Self {
        self.gap = points.into();
        self
    }

    /// Adds to the form. In `ux!`, write it inside the braces.
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.children, child.into_view());
        self
    }

    frame_methods!();
}

impl<T: Data + 'static, A: 'static> IntoView for Form<T, A> {
    fn into_view(self) -> Node {
        let Form { form, on_submit, is_sent, on_done, button, disabled, mut children, gap, frame } = self;
        let form = form.or_else(try_use_context).expect("a `Form` needs `form: form`, with what `form::<T>()` returns");
        let inner = form.inner();
        if children.is_empty() {
            children.extend(inner.root.inside().iter().map(|one| field(form, one, Look::default(), Frame::here())));
        }
        let is_running = inner.is_running;
        let is_off = move || disabled.current() || is_running.get();
        let submit = {
            let (is_off, weak) = (is_off.clone(), Rc::downgrade(&inner));
            move || {
                let Some(inner) = weak.upgrade() else { return };
                if untrack(&is_off) {
                    return;
                }
                let (Some(data), Some(on_submit)) = (form.finish(), &on_submit) else { return };
                if !is_sent {
                    return on_submit((data, Box::new(|_| {})));
                }
                let (sent, on_done) = (inner.sent(), on_done.clone());
                is_running.set(true);
                let done = move |result: Result<A, Refused>| {
                    // The user may have closed the screen in the meantime. The data is at the server then all the same.
                    let is_here = is_running.is_alive();
                    if is_here {
                        is_running.set(false);
                    }
                    match result {
                        Ok(answer) => _ = on_done.as_ref().map(|on_done| on_done(answer)),
                        Err(_) if !is_here => {}
                        Err(Refused::Fields(errors)) => inner.refuse(&inner.without_argument(errors), Some(&sent)),
                        Err(Refused::Other(text)) => inner.whole.set(Some(text)),
                    }
                };
                on_submit((data, Box::new(done)));
            }
        };
        inner.submit.replace(Some(Rc::new(submit)));
        children.push(mistake(inner.whole));
        if let Some(text) = button {
            let button = Button::new().text(text).disabled_with(is_off).on_click(move || form.submit());
            children.push(button.into_view());
        }
        let mut all = children.into_iter().fold(View::new().gap(gap), View::child);
        all.frame = frame;
        all.into_view()
    }
}

/// A text in the color of errors, while there is one.
fn mistake(error: Signal<Option<String>>) -> Node {
    let text = move || error.get().unwrap_or_default();
    let shown = move || vec![Text::new().text_with(text).font_size(13).color(Color::Danger).into_view()];
    Node::when(move || error.with(Option::is_some), shown, Vec::new)
}

/// How one field is to look.
#[derive(Default)]
struct Look {
    placeholder: Option<String>,
    own: Vec<Node>,
}

/// One field of a [`form`], with its label and what is wrong with it. `of` says which one:
/// `Field { of: SignUp::EMAIL }`. It finds the form by the struct.
///
/// An element inside takes the place of the usual one:
///
/// ```
/// use uxide::prelude::*;
/// use uxv::Uxv;
///
/// #[derive(Uxv)]
/// struct Review {
///     #[uxv(min = 1, max = 5)]
///     stars: u8,
/// }
///
/// #[component]
/// fn Rate(given: Signal<u8>) -> impl IntoView {
///     let form = form::<Review>();
///     ux! {
///         Form {
///             form: form,
///             on_submit: move |review: Review| given.set(review.stars),
///             Field {
///                 of: Review::STARS,
///                 label: "How was it?",
///                 Row { for stars in 1..=5_u8 { Button { on_click: move || form.set(Review::STARS, stars), "{stars}" } } }
///             }
///             "Send"
///         }
///     }
/// }
/// # let given = signal(0);
/// # let app = uxide::headless::Headless::mount(move || ux! { Rate { given: given } });
/// # app.click("Send");
/// # assert!(app.texts().contains(&"Fill this in".to_string()));
/// # app.click("4");
/// # app.click("Send");
/// # assert_eq!(given.get(), 4);
/// ```
///
/// A struct inside shows all of its fields, and a list its items, with buttons to add one and to take one away.
pub struct Field<T> {
    of: Option<Spot>,
    form: Option<FormOf<T>>,
    look: Look,
    frame: Frame,
}

impl<T: Data + 'static> Default for Field<T> {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Data + 'static> Field<T> {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Field { of: None, form: None, look: Look::default(), frame: Frame::here() }
    }

    /// Which field of the struct: `SignUp::EMAIL`, `Order::ADDRESS.then(Address::CITY)`, or `line.then(Line::COUNT)`
    /// with an item from [`items`](FormOf::items).
    pub fn of(mut self, field: impl InForm<T>) -> Self {
        self.of = Some(field.spot());
        self
    }

    /// Only needed where two forms of the same struct are on one screen.
    pub fn form(mut self, form: FormOf<T>) -> Self {
        self.form = Some(form);
        self
    }

    /// An example of what goes in, shown while it is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.look.placeholder = Some(placeholder.into());
        self
    }

    /// An element in place of the usual one. In `ux!`, write it inside the braces. It takes part with
    /// [`get`](FormOf::get) and [`set`](FormOf::set).
    pub fn child(mut self, child: impl IntoView) -> Self {
        push_child(&mut self.look.own, child.into_view());
        self
    }
}

impl<T> Field<T> {
    frame_methods!();
}

impl<T: Data + 'static> IntoView for Field<T> {
    fn into_view(self) -> Node {
        let form = self.form.or_else(try_use_context).unwrap_or_else(|| {
            let of = std::any::type_name::<T>();
            panic!("there is no form of `{of}` here: call `form::<{of}>()` in this component or in one above it")
        });
        let of = self.of.expect("a `Field` needs `of`, such as `of: SignUp::EMAIL`");
        // An item that has just been taken out of its list has nothing to show.
        let Some(one) = form.inner().exactly(&of) else { return Node::Fragment(Vec::new()) };
        field(form, &one, self.look, self.frame)
    }
}

/// The words above a struct or a list.
fn heading(title: Prop<String>) -> Text {
    Text::new().text(title).weight(Weight::Semibold)
}

fn title(one: &Rc<One>) -> Prop<String> {
    let one = one.clone();
    if one.name.is_empty() { Prop::Dynamic(Rc::new(move || one.title())) } else { Prop::Static(one.label.clone()) }
}

fn field<T: Data + 'static>(form: FormOf<T>, one: &Rc<One>, look: Look, mut frame: Frame) -> Node {
    let inner = form.inner();
    inner.show(one);
    // The words above it in place of those of the struct. The element inside has them for a screen reader.
    let label = frame.label.take().unwrap_or_else(|| title(one));
    let is_simple = matches!(one.value, Value::Text(_) | Value::YesOrNo(_) | Value::OneOf(..));
    let mut all = if !look.own.is_empty() {
        let label = Text::new().text(label).font_size(13).color(Color::SecondaryText);
        look.own.into_iter().fold(View::new().gap(6).child(label), View::child)
    } else if is_simple {
        let mut all = View::new().gap(6);
        if !matches!(one.value, Value::YesOrNo(_)) {
            all = all.child(Text::new().text(label.clone()).font_size(13).color(Color::SecondaryText));
        }
        all.child(simple(form, one, label, look.placeholder.unwrap_or_default()))
    } else {
        let all = View::new().gap(12).child(heading(label));
        match &one.value {
            Value::Group(_) => fields(form, one, all),
            Value::Many(many) => list(form, one, many, all),
            _ => {
                let (of, name) = (std::any::type_name::<T>(), untrack(|| one.way()));
                panic!("a form cannot show `{name}` of `{of}` by itself: put an element of yours into its `Field`")
            }
        }
    };
    all = all.child(mistake(one.error));
    all.frame = frame;
    all.into_view()
}

fn fields<T: Data + 'static>(form: FormOf<T>, one: &Rc<One>, all: View) -> View {
    one.inside().iter().fold(all, |all, one| all.child(field(form, one, Look::default(), Frame::here())))
}

/// The items of a list, each with a button to take it away, and one to add another.
fn list<T: Data + 'static>(form: FormOf<T>, one: &Rc<One>, many: &Many, all: View) -> View {
    let (items, most) = (many.items, many.most);
    let row = move |id: u64| {
        let Some(one) = items.with_untracked(|all| all.iter().find(|one| one.id == id).cloned()) else {
            return Vec::new();
        };
        let item = FormItem::<T, ()> { id, one: one.me, of: PhantomData };
        let remove = Button::new().text(word("remove", "Remove", &one)).on_click(move || item.remove());
        let row = Row::new().gap(12);
        vec![if let Value::Group(_) = &one.value {
            form.inner().show(&one);
            let mut name = heading(title(&one));
            name.frame.grow = 1.0;
            let all = View::new().gap(12).child(row.align(Align::Center).child(name).child(remove));
            fields(form, &one, all).child(mistake(one.error)).into_view()
        } else {
            let mut frame = Frame::here();
            frame.grow = 1.0;
            row.align(Align::End).child(field(form, &one, Look::default(), frame)).child(remove).into_view()
        }]
    };
    let ids = move || items.with(|all| all.iter().map(|one| one.id).collect::<Vec<_>>());
    let spot = one.clone();
    let add = move || {
        let list = FormItemField::<T, Vec<()>> { spot: Spot { from: Some(spot.me), steps: vec![] }, of: PhantomData };
        form.add(list);
    };
    let add = Button::new().text(word("add", "Add", one)).on_click(add);
    let add = match most {
        Some(most) => add.disabled_with(move || items.with(Vec::len) >= most),
        None => add,
    };
    all.child(Node::each_keyed(ids, |id| *id, row)).child(add)
}

/// The usual element for a value that is not made of others.
fn simple<T: Data + 'static>(form: FormOf<T>, one: &Rc<One>, label: Prop<String>, placeholder: String) -> Node {
    let inner = form.inner();
    match &one.value {
        Value::Text(text) => {
            let input = TextInput::new().value(*text).placeholder(placeholder).label(label).focus(one.focus);
            let input = match one.kind {
                Kind::Email => input.keyboard(Keyboard::Email).content(ContentType::Email).plain(true),
                Kind::Url => input.keyboard(Keyboard::Url).plain(true),
                Kind::Password => input.secure(true).plain(true).content(password(one)),
                Kind::Whole => input.keyboard(Keyboard::Number),
                Kind::Number => input.keyboard(Keyboard::Decimal),
                Kind::Date => input.plain(true),
                Kind::Long => input.multiline(true).max_lines(8),
                Kind::Text => input,
            };
            let id = one.id;
            let input = if one.kind == Kind::Long {
                input
            } else {
                let key = if is_last(one) { ReturnKey::Done } else { ReturnKey::Next };
                let next = Rc::downgrade(&inner);
                input.return_key(key).on_submit(move || {
                    let shown = next.upgrade().map(|inner| inner.in_order()).unwrap_or_default();
                    let mut after = shown.iter().skip_while(|own| own.id != id).skip(1);
                    match after.find(|own| matches!(own.value, Value::Text(_))) {
                        Some(after) => after.focus.take(),
                        None => form.submit(),
                    }
                })
            };
            // An empty field that the user only passes through is no mistake yet.
            let left = one.clone();
            let on_blur = move || {
                if left.is_checked.is_alive() && untrack(|| left.json()) != *left.before.borrow() {
                    left.is_checked.set(true);
                }
            };
            input.on_blur(on_blur).into_view()
        }
        Value::YesOrNo(on) => Checkbox::new().value(*on).text(label).into_view(),
        Value::OneOf(picked, names) => {
            let mut options: Vec<(Option<String>, String)> =
                names.iter().map(|name| (Some(name.clone()), words(name))).collect();
            if !one.is_needed {
                options.insert(0, (None, "–".into()));
            }
            let select = Select::new().value(*picked).options(options).placeholder(placeholder);
            select.label(label).into_view()
        }
        _ => unreachable!("a struct and a list have elements of their own"),
    }
}

/// Whether no text comes after this one in the struct. A list counts as one: it can have some.
fn is_last(one: &One) -> bool {
    fn has_text(one: &Rc<One>) -> bool {
        match &one.value {
            Value::Group(fields) => fields.iter().any(has_text),
            value => matches!(value, Value::Text(_) | Value::Many(_)),
        }
    }
    let Some(up) = one.up.upgrade() else { return true };
    let is_last_here = match &up.value {
        Value::Group(fields) => !fields.iter().skip_while(|own| own.id != one.id).skip(1).any(has_text),
        _ => true,
    };
    is_last_here && is_last(&up)
}

/// Two of them mean that the user makes a new one, which the system can think of and keep.
fn password(one: &One) -> ContentType {
    let around = one.up.upgrade().map(|up| up.inside()).unwrap_or_default();
    let count = around.iter().filter(|one| one.kind == Kind::Password).count();
    if count > 1 { ContentType::NewPassword } else { ContentType::Password }
}

#[cfg(test)]
mod tests {
    use uxv::Uxv;

    use crate::headless::Headless;
    use crate::prelude::*;

    #[derive(Uxv, Clone, Debug, PartialEq)]
    enum Plan {
        Free,
        ForTeams,
    }

    #[derive(Uxv, Clone, Debug, PartialEq)]
    struct SignUp {
        #[uxv(email, rename = "mail", label = "E-mail")]
        email: String,
        #[uxv(password, min = 8)]
        password: String,
        #[uxv(password, same_as = password)]
        again: String,
        #[uxv(min = 18)]
        age: Option<u8>,
        plan: Plan,
        #[uxv(rule = accepted)]
        terms: bool,
    }

    fn accepted(terms: &bool) -> bool {
        *terms
    }

    fn mounted() -> (Headless, FormOf<SignUp>, Signal<Vec<SignUp>>) {
        let (made, sent) = (signal(None), signal(Vec::new()));
        let app = Headless::mount(move || {
            let form = form::<SignUp>();
            made.set(Some(form));
            ux! { Form { form: form, on_submit: move |data| sent.update(|all: &mut Vec<_>| all.push(data)), "Join" } }
        });
        (app, made.get().unwrap(), sent)
    }

    use super::FormOf;

    fn says(app: &Headless, text: &str) -> bool {
        app.texts().iter().any(|own| own == text)
    }

    #[test]
    fn a_form_shows_every_field_of_its_struct_and_gives_the_struct() {
        let (app, form, sent) = mounted();
        for (label, text) in [("E-mail", " ada@example.com "), ("Password", "12345678"), ("Again", "12345678")] {
            assert!(app.type_text(label, text));
        }
        app.type_text("Age", "36");
        app.choose("For teams");
        app.click("Terms");
        assert!(form.is_changed() && form.value().is_ok());
        app.click("Join");
        let (email, password) = ("ada@example.com".to_string(), "12345678".to_string());
        let again = password.clone();
        assert_eq!(sent.get(), [SignUp { email, password, again, age: Some(36), plan: Plan::ForTeams, terms: true }]);
    }

    #[test]
    fn a_mistake_shows_after_the_field_is_left_and_goes_with_the_right_key() {
        let (app, ..) = mounted();
        let wrong = "Write an address such as ada@example.com";
        app.type_text("E-mail", "ada@");
        assert!(!says(&app, wrong), "the user is still typing");
        app.type_text("Password", "1");
        assert!(says(&app, wrong) && !says(&app, "Use at least 8 characters"));
        app.type_text("E-mail", "ada@example.com");
        assert!(!says(&app, wrong));
        // Passing through a field is no mistake.
        app.type_text("Again", "");
        app.type_text("Age", "");
        assert!(!says(&app, "Fill this in"));
    }

    #[test]
    fn the_button_shows_what_is_wrong_and_goes_there() {
        let (app, _, sent) = mounted();
        app.type_text("E-mail", "ada@example.com");
        app.type_text("Password", "12345678");
        app.type_text("Again", "1234567");
        app.type_text("Age", "ten");
        app.click("Join");
        assert_eq!(app.focused().as_deref(), Some("Again"));
        for text in ["It is not the same as “Password”", "Write a whole number", "Choose one", "This is not right"]
        {
            assert!(says(&app, text), "{text}: {:?}", app.texts());
        }
        // A field that names another one follows it.
        app.type_text("Password", "1234567");
        assert!(!says(&app, "It is not the same as “Password”"));
        assert!(sent.get().is_empty());
    }

    #[test]
    fn return_goes_to_the_next_text_and_sends_from_the_last() {
        let (app, ..) = mounted();
        app.submit("E-mail");
        assert_eq!(app.focused().as_deref(), Some("Password"));
        app.submit("Age");
        assert!(says(&app, "Choose one"));
        assert_eq!(app.focused().as_deref(), Some("E-mail"));
    }

    #[test]
    fn what_a_server_says_stays_until_the_field_changes() {
        let (app, form, _) = mounted();
        app.type_text("E-mail", "ada@example.com");
        form.fail(SignUp::EMAIL, "This address has an account");
        form.fail_all("Try again later");
        assert!(says(&app, "This address has an account") && says(&app, "Try again later"));
        assert_eq!(app.focused().as_deref(), Some("E-mail"));
        app.type_text("E-mail", "ada@example.org");
        assert!(!says(&app, "This address has an account"));
        app.click("Join");
        assert!(!says(&app, "Try again later"));

        let errors = SignUp::from_json(r#"{ "mail": "ada", "password": "12345678" }"#).err().unwrap();
        form.refuse(&errors);
        assert!(says(&app, "Write an address such as ada@example.com"));
    }

    #[test]
    fn data_that_comes_late_keeps_what_the_user_has_typed() {
        let (app, form, _) = mounted();
        app.type_text("Age", "40");
        let (email, password) = ("bob@example.com".to_string(), "abcdefgh".to_string());
        let again = password.clone();
        form.fill(SignUp { email, password, again, age: Some(20), plan: Plan::Free, terms: true });
        let now = form.value().unwrap();
        assert_eq!((now.email.as_str(), now.age, now.plan), ("bob@example.com", Some(40), Plan::Free));
        assert!(form.is_changed());
        assert_eq!(form.get(SignUp::AGE), Some(Some(40)));
    }

    #[test]
    fn a_form_in_steps_checks_one_step_and_keeps_the_others() {
        let (step, sent) = (signal(1), signal(0));
        let app = Headless::mount(move || {
            let form = form::<SignUp>();
            ux! {
                Form {
                    form: form,
                    on_submit: move |_| sent.update(|count| *count += 1),
                    if step.get() == 1 {
                        Field { of: SignUp::EMAIL, label: "Your address" }
                        Button {
                            on_click: move || {
                                if form.check(SignUp::EMAIL) {
                                    step.set(2)
                                }
                            },
                            "Next"
                        }
                    } else {
                        Field { of: SignUp::PASSWORD }
                        Field { of: SignUp::AGAIN }
                    }
                    "Join"
                }
            }
        });
        app.click("Next");
        assert!(says(&app, "Write an address such as ada@example.com") && step.get() == 1);
        assert_eq!(app.focused().as_deref(), Some("Your address"));
        app.type_text("Your address", "ada@example.com");
        app.click("Next");
        assert_eq!(step.get(), 2);
        app.type_text("Password", "12345678");
        app.type_text("Again", "12345678");
        app.click("Join");
        // Nothing on the screen is wrong, so the form says what is.
        assert!(says(&app, "Plan: Choose one"), "{:?}", app.texts());
        step.set(1);
        assert_eq!(sent.get(), 0);
    }

    #[test]
    fn a_mistake_without_a_cursor_stands_at_the_button_too() {
        let (app, ..) = mounted();
        for (label, text) in [("E-mail", "ada@example.com"), ("Password", "12345678"), ("Again", "12345678")] {
            app.type_text(label, text);
        }
        app.click("Join");
        assert!(says(&app, "Choose one") && says(&app, "Plan: Choose one"), "{:?}", app.texts());
    }

    #[test]
    fn a_number_with_a_comma_is_a_number() {
        #[derive(Uxv)]
        struct Price {
            price: f64,
            count: Option<i32>,
        }
        let made = signal(None);
        let app = Headless::mount(move || {
            let form = form::<Price>();
            made.set(Some(form));
            ux! { Form { form: form, on_submit: |_| {}, "Save" } }
        });
        let form: FormOf<Price> = made.get().unwrap();
        for (typed, number) in
            [("1 234,5", Some(1234.5)), ("+3", Some(3.0)), ("-0.25", Some(-0.25)), ("", None), ("1e", None)]
        {
            app.type_text("Price", typed);
            assert_eq!(form.value().ok().map(|price| price.price), number, "{typed}");
        }
        app.type_text("Price", "1");
        assert_eq!(form.value().ok().unwrap().count, None);
    }

    #[test]
    fn a_form_says_mistakes_in_the_words_of_the_app() {
        let (app, ..) = mounted();
        set_form_words(|issue| (&*issue.code == "accepted").then(|| "Bez zgody się nie da".into()));
        app.click("Join");
        assert!(says(&app, "Bez zgody się nie da") && says(&app, "Choose one"));
    }

    #[derive(Uxv, Clone, Debug, PartialEq)]
    struct Order {
        customer: String,
        address: Address,
        #[uxv(label = "Invoice to")]
        invoice: Option<Address>,
        #[uxv(min = 1, max = 3, label = "Line")]
        lines: Vec<Line>,
        #[uxv(label = "Tag")]
        tags: Vec<String>,
        #[uxv(min = 1)]
        note: String,
    }

    #[derive(Uxv, Clone, Debug, PartialEq)]
    struct Address {
        #[uxv(min = 1)]
        city: String,
        zip: Option<String>,
    }

    #[derive(Uxv, Clone, Debug, PartialEq)]
    struct Line {
        #[uxv(min = 1)]
        product: String,
        #[uxv(min = 1)]
        count: u32,
    }

    fn ordering() -> (Headless, FormOf<Order>, Signal<Vec<Order>>) {
        let (made, sent) = (signal(None), signal(Vec::new()));
        let app = Headless::mount(move || {
            let form = form::<Order>();
            made.set(Some(form));
            ux! { Form { form: form, on_submit: move |data| sent.update(|all: &mut Vec<_>| all.push(data)), "Send" } }
        });
        (app, made.get().unwrap(), sent)
    }

    fn line(product: &str, count: u32) -> Line {
        Line { product: product.into(), count }
    }

    fn order(lines: Vec<Line>) -> Order {
        let address = Address { city: "Gdynia".into(), zip: None };
        Order { customer: "Ada".into(), address, invoice: None, lines, tags: vec![], note: "Ring".into() }
    }

    #[test]
    fn a_struct_inside_shows_its_fields_and_one_that_may_be_missing_is_missing_while_empty() {
        let (app, form, sent) = ordering();
        app.type_text("Customer", "Ada");
        app.type_text("City", "Gdynia");
        app.type_text("Note", "Ring");
        form.set(Order::LINES, vec![line("Tea", 2)]);
        app.click("Send");
        assert_eq!(sent.get(), [order(vec![line("Tea", 2)])], "{:?}", app.texts());
        // With something in it, it is there, and its rules count.
        form.set(Order::INVOICE.then(Address::ZIP), Some("81-001".into()));
        app.click("Send");
        assert!(sent.get().len() == 1 && says(&app, "Fill this in"));
        form.set(Order::INVOICE.then(Address::CITY), "Sopot".into());
        app.click("Send");
        assert_eq!(sent.get()[1].invoice.as_ref().unwrap().city, "Sopot");
        assert_eq!(form.get(Order::ADDRESS), Some(Address { city: "Gdynia".into(), zip: None }));
    }

    #[test]
    fn a_list_grows_and_shrinks_and_the_others_keep_what_is_in_them() {
        let (app, form, _) = ordering();
        app.click("Send");
        assert!(says(&app, "Add at least 1"));
        for product in ["Tea", "Cups", "Sugar"] {
            form.add(Order::LINES);
            let last = form.items(Order::LINES).pop().unwrap();
            assert_eq!(app.focused().as_deref(), Some("Product"));
            form.set(last.then(Line::PRODUCT), product.into());
        }
        assert!(!says(&app, "Add at least 1") && says(&app, "Line 3"));
        let second = form.items(Order::LINES)[1];
        form.fail(second.then(Line::COUNT), "Only 3 are left");
        // The first "Remove" is that of the first line.
        app.click("Remove");
        let left: Vec<_> = form.items(Order::LINES).iter().map(|one| form.get(one.then(Line::PRODUCT))).collect();
        assert_eq!(left, [Some("Cups".to_string()), Some("Sugar".to_string())]);
        assert!(says(&app, "Only 3 are left") && !says(&app, "Line 3"));
        assert!(form.items(Order::LINES)[0] == second);
        second.remove();
        // What is no longer there has nothing, and does nothing.
        second.remove();
        form.set(second.then(Line::COUNT), 3);
        assert_eq!(form.get(second.then(Line::COUNT)), None);
        assert!(!says(&app, "Only 3 are left") && form.items(Order::LINES).len() == 1);
    }

    #[test]
    fn a_mistake_in_a_list_stands_at_its_field_and_new_items_show_none_yet() {
        let (app, form, _) = ordering();
        form.fill(order(vec![line("Tea", 1), line("Cups", 2)]));
        assert!(!form.is_changed());
        form.set(form.items(Order::LINES)[1].then(Line::COUNT), 0);
        assert!(form.is_changed());
        app.click("Send");
        assert!(says(&app, "It has to be at least 1"));
        assert_eq!(app.focused().as_deref(), Some("Count"));
        form.set(form.items(Order::LINES)[1].then(Line::COUNT), 5);
        assert!(!says(&app, "It has to be at least 1"));
        form.add(Order::LINES);
        assert!(!says(&app, "Fill this in"));
        assert!(!form.check(Order::LINES) && says(&app, "Fill this in"));
    }

    #[test]
    fn a_list_of_texts_has_a_field_for_each_and_data_from_a_server_keeps_a_list_that_was_changed() {
        let (app, form, _) = ordering();
        form.add(Order::TAGS);
        assert!(app.type_text("Tag 1", "new") && form.get(Order::TAGS) == Some(vec!["new".to_string()]));
        let mut data = order(vec![line("Tea", 1)]);
        data.tags = vec!["old".into(), "older".into()];
        form.fill(data);
        assert_eq!(form.get(Order::TAGS), Some(vec!["new".to_string()]));
        assert_eq!(form.get(Order::LINES), Some(vec![line("Tea", 1)]));
    }

    #[test]
    fn return_goes_through_the_items_also_those_that_came_later() {
        let (made, sent) = (signal(None), signal(0));
        let app = Headless::mount(move || {
            let form = form::<Order>();
            made.set(Some(form));
            ux! {
                Form {
                    form: form,
                    on_submit: move |_| sent.update(|count| *count += 1),
                    Field { of: Order::CUSTOMER }
                    Field { of: Order::ADDRESS.then(Address::CITY) }
                    for line in form.items(Order::LINES) {
                        key: line,
                        Row {
                            Field {
                                of: line.then(Line::PRODUCT),
                                label: move || {
                                    format!(
                                        "Product {}",
                                        form.items(Order::LINES).iter().position(|own| *own == line).unwrap_or(9)
                                    )
                                },
                            }
                            Field { of: line.then(Line::COUNT) }
                        }
                    }
                    Field { of: Order::NOTE }
                }
            }
        });
        let form: FormOf<Order> = made.get().unwrap();
        form.add(Order::LINES);
        form.add(Order::LINES);
        let mut way = vec![];
        app.submit("City");
        for _ in 0..3 {
            way.push(app.focused().unwrap());
            let now = way.last().unwrap().clone();
            app.submit(&now);
        }
        // "Count" is there twice, and the test presses return in the first one.
        assert_eq!(way, ["Product 0", "Count", "Product 1"]);
        form.items(Order::LINES)[0].remove();
        app.submit("Count");
        assert_eq!(app.focused().as_deref(), Some("Note"));
        // What is wrong on no screen stands at the button, with the way to it.
        form.fill(order(vec![]));
        form.set(Order::INVOICE.then(Address::ZIP), Some("1".into()));
        form.set(Order::LINES, vec![line("Tea", 1)]);
        form.submit();
        assert!(says(&app, "Invoice to, City: Fill this in"), "{:?}", app.texts());
        assert_eq!(sent.get(), 0);
    }

    #[test]
    fn return_goes_down_the_screen_and_not_down_the_struct() {
        let (made, has_note) = (signal(None), signal(false));
        let sent = signal(0);
        let app = Headless::mount(move || {
            let form = form::<Order>();
            made.set(Some(form));
            // Who asks for the items before they are on the screen does not move them.
            let count = form.items(Order::LINES).len();
            ux! {
                Form {
                    form: form,
                    on_submit: move |_| sent.update(|count| *count += 1),
                    Text { "{count} at first" }
                    Field { of: Order::CUSTOMER }
                    if has_note.get() {
                        Field { of: Order::NOTE }
                    }
                    for line in form.items(Order::LINES) {
                        key: line,
                        Row {
                            Text { text: move || format!("{} in all", form.items(Order::LINES).len()) }
                            Field { of: line.then(Line::PRODUCT) }
                        }
                    }
                    Field { of: Order::ADDRESS.then(Address::CITY) }
                    "Order"
                }
            }
        });
        let form: FormOf<Order> = made.get().unwrap();
        let names = || -> Vec<String> {
            form.inner().in_order().iter().map(|one| format!("{} {}", one.label, one.json())).collect()
        };
        form.set(Order::LINES, vec![line("Tea", 1), line("Milk", 1)]);
        assert_eq!(names(), ["Customer \"\"", "Product \"Tea\"", "Product \"Milk\"", "City \"\""]);
        has_note.set(true);
        form.items(Order::LINES)[0].remove();
        form.add(Order::LINES);
        assert_eq!(names(), ["Customer \"\"", "Note \"\"", "Product \"Milk\"", "Product \"\"", "City \"\""]);
        app.submit("Customer");
        assert_eq!(app.focused().as_deref(), Some("Note"));
        form.set(Order::NOTE, "Ring twice".into());
        app.submit("City");
        assert_eq!(app.focused().as_deref(), Some("Product"));
    }

    #[test]
    fn a_struct_that_contains_itself_takes_an_element_of_the_app() {
        #[derive(Uxv)]
        struct Part {
            name: String,
            inner: Option<Box<Part>>,
            parts: Vec<Part>,
        }
        let made = signal(None);
        let app = Headless::mount(move || {
            let form = form::<Part>();
            made.set(Some(form));
            ux! { Form { form: form, on_submit: |_| {}, Field { of: Part::NAME } Field { of: Part::PARTS } "Save" } }
        });
        let form: FormOf<Part> = made.get().unwrap();
        form.set(Part::INNER, Some(Box::new(Part { name: "a".into(), inner: None, parts: vec![] })));
        assert_eq!(form.get(Part::INNER).flatten().unwrap().name, "a");
        assert!(app.texts().contains(&"Parts".to_string()));
    }

    /// An app for Linux or Windows has no server in it, so these are not there in its build.
    #[cfg(not(any(uxide_gtk, uxide_windows)))]
    mod with_a_server {
        use uxv::Uxv;

        use super::{FormOf, says};
        use crate::headless::Headless;
        use crate::prelude::*;

        mod api {
            use uxv::Uxv;

            use crate::rpc;

            #[rpc::root]
            #[derive(Clone)]
            pub struct App;

            #[derive(Uxv, rpc::Error, Debug, Clone, PartialEq)]
            pub enum OrderError {
                Closed,
            }

            impl std::fmt::Display for OrderError {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("We are closed today")
                }
            }

            #[derive(Uxv, Debug, Clone, PartialEq)]
            pub struct Placed {
                pub id: u32,
            }

            #[rpc::mutation]
            pub async fn place(app: App, order: super::Wanted) -> rpc::Result<Placed, OrderError> {
                let _ = app;
                if order.note == "closed" { Err(OrderError::Closed.into()) } else { Ok(Placed { id: 7 }) }
            }

            rpc::router! { place }
        }

        #[derive(Uxv, Clone, Debug, PartialEq)]
        pub struct Wanted {
            lines: Vec<WantedLine>,
            note: String,
        }

        #[derive(Uxv, Clone, Debug, PartialEq)]
        pub struct WantedLine {
            #[uxv(server = in_stock)]
            count: u32,
        }

        #[crate::rpc::server]
        async fn in_stock(count: &u32, _app: &api::App) -> Result<(), String> {
            if *count <= 3 { Ok(()) } else { Err("Only 3 are left".into()) }
        }

        fn wanting() -> (Headless, FormOf<Wanted>, Signal<Vec<u32>>) {
            let (made, done) = (signal(None), signal(Vec::new()));
            let app = Headless::mount(move || {
                let form = form::<Wanted>();
                made.set(Some(form));
                ux! {
                    Form {
                        form: form,
                        on_submit: api::place,
                        on_done: move |placed| done.update(|all: &mut Vec<_>| all.push(placed.id)),
                        "Order"
                    }
                }
            });
            let form: FormOf<Wanted> = made.get().unwrap();
            form.fill(Wanted { lines: vec![WantedLine { count: 1 }, WantedLine { count: 9 }], note: "".into() });
            (app, form, done)
        }

        #[test]
        fn a_procedure_gets_the_data_and_what_it_refuses_stands_at_its_field() {
            let (app, form, done) = wanting();
            app.click("Order");
            assert!(form.is_running().get() && !app.click("Order"), "the button is off while the data is on its way");
            // The answer is about the line that was the second one when it went.
            form.items(Wanted::LINES)[0].remove();
            app.answer_from(&api::router(api::App));
            assert!(says(&app, "Only 3 are left") && !form.is_running().get(), "{:?}", app.texts());
            assert_eq!(app.focused().as_deref(), Some("Count"));
            form.set(form.items(Wanted::LINES)[0].then(WantedLine::COUNT), 2);
            assert!(!says(&app, "Only 3 are left"));
            app.click("Order");
            app.answer_from(&api::router(api::App));
            assert_eq!(done.get(), [7]);
        }

        #[test]
        fn an_answer_about_a_value_that_has_changed_since_shows_nothing() {
            let (app, form, _) = wanting();
            app.click("Order");
            form.set(form.items(Wanted::LINES)[1].then(WantedLine::COUNT), 2);
            app.answer_from(&api::router(api::App));
            assert!(!says(&app, "Only 3 are left"), "{:?}", app.texts());
        }

        #[test]
        fn an_error_of_the_procedure_stands_at_the_button() {
            let (app, form, done) = wanting();
            form.fill(Wanted { lines: vec![], note: "closed".into() });
            app.click("Order");
            app.answer_from(&api::router(api::App));
            assert!(says(&app, "We are closed today") && done.get().is_empty(), "{:?}", app.texts());
            app.click("Order");
            assert!(!says(&app, "We are closed today"));
        }
    }

    #[test]
    fn the_buttons_of_a_list_speak_the_language_of_the_app() {
        set_form_words(|issue| match &*issue.code {
            "add" => Some(format!("Dodaj do {}", issue.path.len())),
            "remove" => Some("Usuń".into()),
            _ => None,
        });
        let (app, form, _) = ordering();
        form.add(Order::LINES);
        assert!(app.buttons().contains(&"Dodaj do 1".to_string()) && app.click("Usuń"), "{:?}", app.buttons());
    }
}
