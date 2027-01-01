//! Forms that come from a struct: see [`form`].

use std::borrow::Cow;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use uxv::{Data, Errors, Field as Name, Issue, Json, Step, Uxv};

use crate::context::handler_with;
use crate::handles::{Focus, focus_handle};
use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::reactive::{Signal, batch, effect, on_cleanup, signal, untrack};
use crate::view::{
    Appear, Button, Color, ContentType, Frame, IntoView, Keyboard, Node, Prop, ReturnKey, Text, TextInput, View,
    frame_methods, frame_number, push_child,
};
use crate::{Checkbox, Select, provide_context, try_use_context};

/// What a field holds while the user changes it. A text stays as it was typed.
enum Value {
    /// Also of a number.
    Text(Signal<String>),
    YesOrNo(Signal<bool>),
    OneOf(Signal<Option<String>>, Vec<String>),
    /// What only the app can show, with an element of its own.
    Other(Signal<Json<'static>>),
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

struct One {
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
}

impl One {
    fn new(name: &str, schema: &Json<'static>, whole: &Json<'static>, is_needed: bool) -> One {
        // Behind a reference stands a struct or an enum, and behind `anyOf` what may be missing.
        let mut of = schema;
        loop {
            let reference = of.get("$ref").and_then(Json::as_text).and_then(|path| path.strip_prefix("#/$defs/"));
            let inner = match reference {
                Some(name) => whole.get("$defs").and_then(|all| all.get(name)),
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
        let names = of.get("enum").map(Json::items).unwrap_or_default();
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
            _ => (Kind::Text, Value::Other(signal(usual.unwrap_or_default()))),
        };
        let one = One {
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
        };
        one.before.replace(one.json());
        one
    }

    /// The value as JSON, and `null` if there is none. Reactive.
    fn json(&self) -> Json<'static> {
        match &self.value {
            Value::Text(text) => text.with(|text| self.read(text)),
            Value::YesOrNo(on) => on.get().into(),
            Value::OneOf(picked, _) => picked.get().map_or(Json::Null, Json::from),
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
            Value::Other(other) => other.set(json.clone().into_owned()),
        }
    }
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
/// The codes are those of [uxv](https://docs.rs/uxv), and the name of the function for a `rule` of your own.
pub fn set_form_words(say: impl Fn(&Issue) -> Option<String> + 'static) {
    SAY.set(Some(Rc::new(say)));
}

struct Inner {
    fields: Vec<One>,
    /// What is wrong with the whole, or with a field that is not on the screen.
    whole: Signal<Option<String>>,
    /// The places of the fields on the screen, in order.
    shown: RefCell<Vec<usize>>,
    submit: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Inner {
    fn place(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|one| one.name == name)
    }

    /// All of it as JSON. What is not there is left out.
    fn json(&self) -> Json<'static> {
        let all = self.fields.iter().map(|one| (one.name.clone().into(), one.json()));
        Json::Object(all.filter(|(_, json): &(Cow<'static, str>, _)| *json != Json::Null).collect())
    }

    fn is_choice(&self, issue: &Issue) -> bool {
        let [Step::Key(name)] = &issue.path[..] else { return false };
        self.place(name).is_some_and(|place| matches!(self.fields[place].value, Value::OneOf(..)))
    }

    fn say(&self, issue: &Issue) -> String {
        if let Some(own) = SAY.with_borrow(Clone::clone).and_then(|say| say(issue)) {
            return own;
        }
        let limit = issue.limit.as_deref().unwrap_or_default();
        match &*issue.code {
            "required" if self.is_choice(issue) => "Choose one".into(),
            "required" => "Fill this in".into(),
            "minLength" | "minItems" if limit == "1" => "Fill this in".into(),
            "minLength" => format!("Use at least {limit} characters"),
            "maxLength" => format!("Use at most {limit} characters"),
            "minimum" => format!("It has to be at least {limit}"),
            "maximum" => format!("It can be at most {limit}"),
            "minItems" => format!("Add at least {limit}"),
            "maxItems" => format!("There can be at most {limit}"),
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
                let other = self.place(limit).map_or(limit, |place| &self.fields[place].label);
                format!("It is not the same as “{other}”")
            }
            _ => "This is not right".into(),
        }
    }

    /// The first mistake of each field, and of the whole.
    fn sorted(&self, errors: &Errors) -> (Vec<Option<String>>, Option<String>) {
        let (mut fields, mut whole) = (vec![None; self.fields.len()], None);
        for issue in &errors.0 {
            let place = match issue.path.first() {
                Some(Step::Key(name)) => self.place(name),
                _ => None,
            };
            let text = || self.say(issue);
            match place {
                Some(place) => _ = fields[place].get_or_insert_with(text),
                None => _ = whole.get_or_insert_with(text),
            }
        }
        (fields, whole)
    }

    /// Looks at everything again, and shows it at the fields that are checked. Returns what is wrong with each.
    fn look<T: Data>(&self) -> (Option<T>, Vec<Option<String>>, Option<String>) {
        let (value, (mut wrong, whole)) = match T::from_value(self.json()) {
            Ok(value) => (Some(value), (vec![None; self.fields.len()], None)),
            Err(errors) => (None, self.sorted(&errors)),
        };
        for (one, wrong) in self.fields.iter().zip(&mut wrong) {
            if let Some((about, text)) = one.told.get()
                && about == one.json()
            {
                *wrong = Some(text);
            }
            let shown = wrong.clone().filter(|_| one.is_checked.get());
            if one.error.with_untracked(|error| *error != shown) {
                one.error.set(shown);
            }
        }
        (value, wrong, whole)
    }

    /// Takes the user to the first of these fields that is wrong. Returns whether the cursor could go there: it can go
    /// into a text, and not into a list or a checkbox.
    fn go_to_first(&self, wrong: impl Fn(usize) -> bool) -> bool {
        let first = self.shown.borrow().iter().copied().find(|place| wrong(*place));
        match first.map(|place| &self.fields[place]) {
            Some(One { value: Value::Text(_), focus, .. }) => {
                focus.take();
                true
            }
            _ => false,
        }
    }
}

/// One field or several of a struct, for [`FormOf::check`]: `SignUp::EMAIL` or `(SignUp::EMAIL, SignUp::AGE)`.
#[diagnostic::on_unimplemented(
    message = "expected a field of `{T}`, or several in parentheses",
    note = "write `form.check((SignUp::EMAIL, SignUp::AGE))`, with up to twelve"
)]
pub trait Names<T> {
    #[doc(hidden)]
    fn names(self) -> Vec<&'static str>;
}

impl<T, V> Names<T> for Name<T, V> {
    fn names(self) -> Vec<&'static str> {
        vec![self.name()]
    }
}

macro_rules! names {
    ($($($name:ident)+;)*) => {$(
        impl<T, $($name),+> Names<T> for ($(Name<T, $name>,)+) {
            #[allow(non_snake_case)]
            fn names(self) -> Vec<&'static str> {
                let ($($name,)+) = self;
                vec![$($name.name()),+]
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
    let schema = T::json_schema();
    let needed = schema.get("required").map(Json::items).unwrap_or_default();
    let properties = schema.get("properties").map(Json::entries).unwrap_or_default();
    let fields = properties.iter().map(|(name, field)| {
        let is_needed = needed.iter().any(|needed| needed.as_text() == Some(&**name));
        One::new(name, field, &schema, is_needed)
    });
    let inner = Rc::new(Inner {
        fields: fields.collect(),
        whole: signal(None),
        shown: RefCell::default(),
        submit: RefCell::default(),
    });
    let form = FormOf { inner: signal(inner.clone()), of: PhantomData };
    provide_context(form);
    effect(move || {
        // Until the user has left a field, there is nothing to show.
        if inner.fields.iter().any(|one| one.is_checked.get()) {
            inner.look::<T>();
        }
    });
    form
}

impl<T: Data + 'static> FormOf<T> {
    fn inner(&self) -> Rc<Inner> {
        self.inner.get_untracked()
    }

    fn one<V, R>(&self, field: Name<T, V>, run: impl FnOnce(&One) -> R) -> R {
        let inner = self.inner();
        let place = inner.place(field.name()).expect("the schema of a struct has all of its fields");
        run(&inner.fields[place])
    }

    /// What is in it now, if nothing is wrong. Reactive, and shows no mistakes.
    pub fn value(&self) -> Result<T, Errors> {
        T::from_value(self.inner().json())
    }

    /// What a field holds, or `None` if that does not fit. Reactive.
    pub fn get<V: Data>(&self, field: Name<T, V>) -> Option<V> {
        let json = self.one(field, One::json);
        if json == Json::Null { V::missing() } else { V::from_value(json).ok() }
    }

    /// Changes a field, as if the user had done it. This is how an element of your own takes part.
    pub fn set<V: Uxv>(&self, field: Name<T, V>, value: V) {
        let text = value.to_json();
        self.one(field, |one| one.set(&Json::parse(&text).unwrap_or_default()));
    }

    /// Puts data into the fields, such as what a server has. What the user has changed already stays.
    pub fn fill(&self, data: T) {
        let text = data.to_json();
        let all = Json::parse(&text).unwrap_or_default();
        batch(|| {
            for one in &self.inner().fields {
                let now = untrack(|| one.json());
                if now == *one.before.borrow() {
                    one.set(all.get(&one.name).unwrap_or(&Json::Null));
                    one.before.replace(untrack(|| one.json()));
                }
            }
        });
    }

    /// Whether the user has changed something. Reactive.
    pub fn is_changed(&self) -> bool {
        // Each is read, so that whoever asks hears of all of them.
        self.inner().fields.iter().filter(|one| one.json() != *one.before.borrow()).count() > 0
    }

    /// Checks only these fields and shows what is wrong with them, for a form in steps:
    /// `if form.check((SignUp::EMAIL, SignUp::AGE)) { step.set(2) }`.
    pub fn check(&self, fields: impl Names<T>) -> bool {
        let inner = self.inner();
        let places: Vec<usize> = fields.names().into_iter().filter_map(|name| inner.place(name)).collect();
        batch(|| places.iter().for_each(|place| inner.fields[*place].is_checked.set(true)));
        let (_, wrong, _) = untrack(|| inner.look::<T>());
        inner.go_to_first(|place| places.contains(&place) && wrong[place].is_some());
        places.iter().all(|place| wrong[*place].is_none())
    }

    /// Shows a mistake at a field that only a server can know, such as a name that is taken. It goes when the user
    /// changes the field.
    pub fn fail<V>(&self, field: Name<T, V>, text: impl std::fmt::Display) {
        self.one(field, |one| {
            let about = untrack(|| one.json());
            batch(|| {
                one.told.set(Some((about, text.to_string())));
                one.is_checked.set(true);
            });
        });
        let inner = self.inner();
        inner.go_to_first(|place| inner.fields[place].name == field.name());
    }

    /// Shows a mistake that belongs to no field, such as "No connection". It goes with the next try.
    pub fn fail_all(&self, text: impl std::fmt::Display) {
        self.inner().whole.set(Some(text.to_string()));
    }

    /// Shows what a server has found with the same struct, each at its field.
    pub fn refuse(&self, errors: &Errors) {
        let inner = self.inner();
        let (fields, whole) = inner.sorted(errors);
        batch(|| {
            for (one, wrong) in inner.fields.iter().zip(&fields) {
                if let Some(wrong) = wrong {
                    one.told.set(Some((untrack(|| one.json()), wrong.clone())));
                    one.is_checked.set(true);
                }
            }
            inner.whole.set(whole);
        });
        inner.go_to_first(|place| fields[place].is_some());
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
            for one in &inner.fields {
                one.told.set(None);
                one.is_checked.set(true);
            }
        });
        let (value, wrong, whole) = untrack(|| inner.look::<T>());
        if value.is_some() {
            return value;
        }
        // A mistake that the user does not see would be a button that does nothing. So without a cursor at it, it
        // stands at the button too.
        let text = (!inner.go_to_first(|place| wrong[place].is_some())).then(|| {
            let shown = inner.shown.borrow();
            let places = shown.iter().copied().chain(0..inner.fields.len());
            places
                .into_iter()
                .find_map(|place| Some(format!("{}: {}", inner.fields[place].label, wrong[place].as_ref()?)))
        });
        if let Some(text) = whole.or(text.flatten()) {
            inner.whole.set(Some(text));
        }
        None
    }
}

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
pub struct Form<T> {
    form: Option<FormOf<T>>,
    on_submit: Option<Rc<dyn Fn(T)>>,
    button: Option<Prop<String>>,
    disabled: Prop<bool>,
    children: Vec<Node>,
    gap: f64,
    frame: Frame,
}

impl<T: Data + 'static> Default for Form<T> {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Data + 'static> Form<T> {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Form {
            form: None,
            on_submit: None,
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

    /// Runs with the data when nothing is wrong with it.
    #[track_caller]
    pub fn on_submit(mut self, handler: impl Fn(T) + 'static) -> Self {
        self.on_submit = Some(Rc::new(handler_with("on_submit", handler)));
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

impl<T: Data + 'static> IntoView for Form<T> {
    fn into_view(self) -> Node {
        let Form { form, on_submit, button, disabled, mut children, gap, frame } = self;
        let form = form.or_else(try_use_context).expect("a `Form` needs `form: form`, with what `form::<T>()` returns");
        let inner = form.inner();
        if children.is_empty() {
            let names = inner.fields.iter().map(|one| one.name.clone());
            children.extend(names.map(|name| field::<T>(form, &name, Look::default(), Frame::here())));
        }
        let is_off = disabled.clone();
        let submit = move || {
            if untrack(|| is_off.current()) {
                return;
            }
            if let (Some(data), Some(on_submit)) = (form.finish(), &on_submit) {
                on_submit(data);
            }
        };
        inner.submit.replace(Some(Rc::new(submit)));
        let whole = inner.whole;
        children.push(mistake(whole));
        if let Some(text) = button {
            children.push(Button::new().text(text).disabled(disabled).on_click(move || form.submit()).into_view());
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
pub struct Field<T> {
    of: Option<&'static str>,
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

    /// Which field of the struct: `SignUp::EMAIL`.
    pub fn of<V>(mut self, field: Name<T, V>) -> Self {
        self.of = Some(field.name());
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
        field(form, of, self.look, self.frame)
    }
}

fn field<T: Data + 'static>(form: FormOf<T>, name: &str, look: Look, mut frame: Frame) -> Node {
    let inner = form.inner();
    let place = inner.place(name).expect("the schema of a struct has all of its fields");
    inner.shown.borrow_mut().push(place);
    on_cleanup({
        let inner = inner.clone();
        move || {
            let mut shown = inner.shown.borrow_mut();
            if let Some(at) = shown.iter().position(|own| *own == place) {
                shown.remove(at);
            }
        }
    });
    let one = &inner.fields[place];
    // The words above it in place of those of the struct. The element inside has them for a screen reader.
    let label = frame.label.take().unwrap_or_else(|| Prop::Static(one.label.clone()));
    let placeholder = look.placeholder.unwrap_or_default();
    let is_checked = one.is_checked;
    let has_own = !look.own.is_empty();
    let element = if has_own {
        look.own
    } else {
        vec![match &one.value {
            Value::Text(text) => {
                let input =
                    TextInput::new().value(*text).placeholder(placeholder).label(label.clone()).focus(one.focus);
                let input = match one.kind {
                    Kind::Email => input.keyboard(Keyboard::Email).content(ContentType::Email).plain(true),
                    Kind::Url => input.keyboard(Keyboard::Url).plain(true),
                    Kind::Password => input.secure(true).plain(true).content(password(&inner)),
                    Kind::Whole => input.keyboard(Keyboard::Number),
                    Kind::Number => input.keyboard(Keyboard::Decimal),
                    Kind::Date => input.plain(true),
                    Kind::Long => input.multiline(true).max_lines(8),
                    Kind::Text => input,
                };
                let texts = |one: &One| matches!(one.value, Value::Text(_));
                let is_last = !inner.fields[place + 1..].iter().any(texts);
                let input = if one.kind == Kind::Long {
                    input
                } else {
                    let next = inner.clone();
                    input.return_key(if is_last { ReturnKey::Done } else { ReturnKey::Next }).on_submit(move || {
                        let shown = next.shown.borrow().clone();
                        let after = shown.iter().skip_while(|own| **own != place).skip(1);
                        match after.copied().find(|own| texts(&next.fields[*own])) {
                            Some(after) => next.fields[after].focus.take(),
                            None => form.submit(),
                        }
                    })
                };
                // An empty field that the user only passes through is no mistake yet.
                let left = inner.clone();
                let on_blur = move || {
                    let one = &left.fields[place];
                    if is_checked.is_alive() && untrack(|| one.json()) != *one.before.borrow() {
                        is_checked.set(true);
                    }
                };
                input.on_blur(on_blur).into_view()
            }
            Value::YesOrNo(on) => Checkbox::new().value(*on).text(label.clone()).into_view(),
            Value::OneOf(picked, names) => {
                let mut options: Vec<(Option<String>, String)> =
                    names.iter().map(|name| (Some(name.clone()), words(name))).collect();
                if !one.is_needed {
                    options.insert(0, (None, "–".into()));
                }
                let select = Select::new().value(*picked).options(options).placeholder(placeholder);
                select.label(label.clone()).into_view()
            }
            Value::Other(_) => {
                let (of, name) = (std::any::type_name::<T>(), &one.name);
                panic!("a form cannot show `{name}` of `{of}` by itself: put an element of yours into its `Field`")
            }
        }]
    };
    let mut all = View::new().gap(6);
    if has_own || !matches!(one.value, Value::YesOrNo(_)) {
        all = all.child(Text::new().text(label).font_size(13).color(Color::SecondaryText));
    }
    all = element.into_iter().fold(all, View::child).child(mistake(one.error));
    all.frame = frame;
    all.into_view()
}

/// Two of them mean that the user makes a new one, which the system can think of and keep.
fn password(inner: &Inner) -> ContentType {
    let count = inner.fields.iter().filter(|one| one.kind == Kind::Password).count();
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
}
