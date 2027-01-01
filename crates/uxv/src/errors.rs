//! What is wrong with data, and where.

use std::borrow::Cow;
use std::fmt;

use crate::{Json, Place, Schemas, Uxv};

/// One step on the way to a value: the key of an object, or the place in a list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Step {
    Key(Cow<'static, str>),
    At(usize),
}

impl Uxv for Step {
    fn read(json: Json<'_>, at: &mut Check) -> Option<Self> {
        match json {
            Json::Text(key) => Some(Step::Key(key.into_owned().into())),
            json => usize::read(json, at).map(Step::At),
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            Step::Key(key) => key.write(out),
            Step::At(index) => index.write(out),
        }
    }

    fn schema(schemas: &mut Schemas) -> Json<'static> {
        Json::Object(Vec::new()).with("anyOf", vec![String::schema(schemas), usize::schema(schemas)])
    }
}

/// One thing that is wrong.
///
/// It has a code and no sentence, so that an app can say it in the language of its user. Most codes are words of
/// JSON Schema. [`message`](Self::message) has a sentence in English.
///
/// | Code | The value |
/// |---|---|
/// | `syntax` | is no JSON at all. `limit` says what should be where |
/// | `type` | is of another kind. `limit` is the one that it should be |
/// | `required` | is missing |
/// | `additionalProperties` | has a key that the struct does not have |
/// | `uniqueKeys` | has the same key twice. `limit` is that key, if it is one of a struct |
/// | `enum` | is none of those in `limit` |
/// | `anyOf` | fits no variant. Behind it stands what the closest one lacks |
/// | `minLength`, `maxLength` | is a text with too few or too many characters |
/// | `minimum`, `maximum` | is too small or too large |
/// | `minItems`, `maxItems` | has too few or too many items |
/// | `format` | is not an `email`, `url`, `uuid`, `date` or `date-time`, as `limit` says |
/// | `same` | differs from the field in `limit` |
/// | the name of a function | was refused by your own rule |
#[derive(Debug, Clone, PartialEq, Eq, Hash, uxv_macros::Uxv)]
pub struct Issue {
    /// Where it is. Empty for the whole.
    pub path: Vec<Step>,
    pub code: Cow<'static, str>,
    /// What belongs to the code, such as the smallest number that is allowed.
    pub limit: Option<Cow<'static, str>>,
    /// What to say about it to the person who has made the mistake, from a rule that knows more than others.
    pub text: Option<Cow<'static, str>>,
}

impl Issue {
    pub fn new(code: impl Into<Cow<'static, str>>, limit: Option<Cow<'static, str>>) -> Self {
        Issue { path: Vec::new(), code: code.into(), limit, text: None }
    }

    /// Adds what to say about it: `Issue::new("sold_out", None).text("Only 3 of these are left")`.
    pub fn text(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The same in a field.
    pub fn at(mut self, field: impl Into<Cow<'static, str>>) -> Self {
        self.path.insert(0, Step::Key(field.into()));
        self
    }

    /// A sentence in English, without the place.
    pub fn message(&self) -> String {
        if let Some(text) = &self.text {
            return text.to_string();
        }
        let limit = self.limit.as_deref().unwrap_or_default();
        match &*self.code {
            "syntax" => format!("is not JSON: expected {limit}"),
            "type" => format!("is not of the type {limit}"),
            "required" => "is missing".into(),
            "additionalProperties" => "is not known here".into(),
            "uniqueKeys" => "has the same key twice".into(),
            "enum" => format!("is none of {limit}"),
            "anyOf" => "fits none of the variants".into(),
            "minLength" | "minItems" if limit == "1" => "is empty".into(),
            "minLength" => format!("has fewer than {limit} characters"),
            "maxLength" => format!("has more than {limit} characters"),
            "minimum" => format!("is less than {limit}"),
            "maximum" => format!("is more than {limit}"),
            "minItems" => format!("has fewer than {limit} items"),
            "maxItems" => format!("has more than {limit} items"),
            "format" => format!("is not of the form {limit}"),
            "same" => format!("is not the same as {limit}"),
            own => format!("is refused by the rule `{own}`"),
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, step) in self.path.iter().enumerate() {
            match step {
                Step::Key(key) if index > 0 => write!(formatter, ".{key}")?,
                Step::Key(key) => formatter.write_str(key)?,
                Step::At(at) => write!(formatter, "[{at}]")?,
            }
        }
        if !self.path.is_empty() {
            formatter.write_str(if self.text.is_some() { ": " } else { " " })?;
        }
        formatter.write_str(&self.message())
    }
}

/// Everything that is wrong, not only the first thing, up to 100 of them. Never empty.
///
/// It can be written and read as JSON, so a server can answer with it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uxv_macros::Uxv)]
pub struct Errors(pub Vec<Issue>);

impl Errors {
    /// What is wrong with a field of the whole, and with nothing inside of it.
    pub fn of<'a>(&'a self, field: &str) -> impl Iterator<Item = &'a Issue> {
        let field = Step::Key(field.to_string().into());
        self.0.iter().filter(move |issue| issue.path == [field.clone()])
    }
}

impl From<Issue> for Errors {
    fn from(issue: Issue) -> Self {
        Errors(vec![issue])
    }
}

impl fmt::Display for Errors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, issue) in self.0.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            write!(formatter, "{issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Errors {}

/// Somebody who sends a million wrong values should not get a million answers.
const MOST: usize = 100;

/// Collects what is wrong while data is read or checked, and knows where that is.
#[derive(Debug, Default)]
pub struct Check {
    place: Place,
    issues: Vec<Issue>,
}

impl Check {
    /// Something is wrong with the value here. After 100 of them no more are kept.
    pub fn issue(&mut self, code: impl Into<Cow<'static, str>>, limit: Option<Cow<'static, str>>) {
        if self.issues.len() < MOST {
            self.issues.push(Issue { path: self.place.steps.clone(), ..Issue::new(code, limit) });
        }
    }

    /// Goes into a field, and comes back.
    pub fn key<T>(&mut self, key: impl Into<Cow<'static, str>>, run: impl FnOnce(&mut Self) -> T) -> T {
        self.step(Step::Key(key.into()), run)
    }

    /// Goes to an item of a list, and comes back.
    pub fn item<T>(&mut self, index: usize, run: impl FnOnce(&mut Self) -> T) -> T {
        self.step(Step::At(index), run)
    }

    fn step<T>(&mut self, step: Step, run: impl FnOnce(&mut Self) -> T) -> T {
        self.place.steps.push(step);
        let result = run(self);
        self.place.steps.pop();
        result
    }

    /// Where it is now.
    pub(crate) fn place(&self) -> &Place {
        &self.place
    }

    /// From here on, `indexes` count from this place. Returns from where they did.
    #[doc(hidden)]
    pub fn begin(&mut self) -> usize {
        std::mem::replace(&mut self.place.whole, self.place.steps.len())
    }

    #[doc(hidden)]
    pub fn from(&mut self, whole: usize) -> usize {
        std::mem::replace(&mut self.place.whole, whole)
    }

    /// Whether nothing is wrong here, nor with anything inside. Once there are so many mistakes that the next ones
    /// are not kept, nobody can tell any more.
    #[doc(hidden)]
    pub fn is_right(&self) -> bool {
        self.issues.len() < MOST && !self.issues.iter().any(|issue| issue.path.starts_with(&self.place.steps))
    }

    /// Adds a mistake whose path begins here.
    pub(crate) fn inside(&mut self, mut issue: Issue) {
        issue.path.splice(..0, self.place.steps.iter().cloned());
        self.add(vec![issue]);
    }

    /// Runs something as if it were at this place.
    pub(crate) fn stand(&mut self, path: Vec<Step>, run: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.place.steps, path);
        run(self);
        self.place.steps = before;
    }

    pub(crate) fn is_full(&self) -> bool {
        self.issues.len() >= MOST
    }

    pub(crate) fn depth(&self) -> usize {
        self.place.steps.len()
    }

    /// Tries something whose issues may not count.
    pub(crate) fn aside<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> (T, Vec<Issue>) {
        let before = std::mem::take(&mut self.issues);
        let result = run(self);
        (result, std::mem::replace(&mut self.issues, before))
    }

    pub(crate) fn add(&mut self, issues: Vec<Issue>) {
        self.issues.extend(issues);
        self.issues.truncate(MOST);
    }

    /// The value, or everything that is wrong.
    #[doc(hidden)]
    pub fn end<T>(self, value: Option<T>) -> Result<T, Errors> {
        match value {
            Some(value) if self.issues.is_empty() => Ok(value),
            // A reader of one's own that gives nothing and says nothing.
            _ if self.issues.is_empty() => Err(Issue::new("type", None).into()),
            _ => Err(Errors(self.issues)),
        }
    }
}
