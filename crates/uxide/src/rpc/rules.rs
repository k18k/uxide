//! Rules of an input that only the server can check: they run after all others and before the procedure.

use std::any::Any;
use std::cell::Cell;
use std::fmt::Display;

use uxv::made::{Alone, Contexts, Serving, Stopped, Wrong};
use uxv::{Errors, Issue, Json, Part};

use super::error::{Error, OwnError, Reason, Refusal};
use super::service::{Limits, Outcome, wrong};

/// A context that threads can share, which a rule needs to borrow it.
pub struct Shared<'a, C>(pub &'a C);

type Any2<'a> = &'a (dyn Any + Send + Sync);

pub trait IsShared<'a> {
    fn shared(&self) -> Option<Any2<'a>>;
}

impl<'a, C: Any + Send + Sync> IsShared<'a> for &Shared<'a, C> {
    fn shared(&self) -> Option<Any2<'a>> {
        Some(self.0)
    }
}

/// Any other. The compiler refuses a rule that asks for it.
pub trait IsNotShared<'a> {
    fn shared(&self) -> Option<Any2<'a>>;
}

impl<'a, C> IsNotShared<'a> for Shared<'a, C> {
    fn shared(&self) -> Option<Any2<'a>> {
        None
    }
}

pub struct Rules<'a> {
    found: Serving<'a>,
    most: usize,
}

impl<'a> Rules<'a> {
    pub fn new(root: Any2<'a>, context: Option<Any2<'a>>, limits: Limits) -> Self {
        let most = limits.max_rules.unwrap_or(1000);
        Rules { found: Serving::new(Contexts([Some(root), context]), most), most }
    }

    pub fn add<T: Part<Alone>>(&mut self, name: &'static str, argument: &'a T) {
        self.found.key(name, |at| argument.serve(&Alone, at));
    }

    /// The answer, if something is wrong.
    pub async fn run(self) -> Result<Option<Outcome>, Refusal> {
        let most = self.most;
        match self.found.run().await {
            Ok(Ok(())) => Ok(None),
            Ok(Err(errors)) => Ok(Some(wrong(&errors))),
            Err(Stopped::TooMany) => Err(Refusal::new(422, format!("This is too much at once: over {most} checks"))),
            Err(Stopped::Failed(why)) => {
                Err(why.downcast().map_or_else(|_| Refusal::internal("a rule has failed"), |refusal| *refusal))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// What a rule may answer with
// ---------------------------------------------------------------------------

/// The answer of a rule. `(&&&Said(…)).verdict()` takes the first way that fits its type.
pub struct Said<T>(pub Cell<Option<T>>);

type Verdict = Result<(), Wrong>;

impl<T> Said<T> {
    fn take(&self) -> T {
        self.0.take().expect("an answer is read once")
    }
}

fn failed(refusal: Refusal) -> Verdict {
    Err(Wrong::Failed(Box::new(refusal)))
}

fn yes(is_fine: bool) -> Verdict {
    if is_fine { Ok(()) } else { Err(Wrong::Rule) }
}

fn issues(errors: impl Into<Errors>) -> Verdict {
    Err(Wrong::Issues(errors.into()))
}

/// The name of an error of the app is the code, and its `Display` what people read.
fn own(error: &impl OwnError) -> Verdict {
    let json = error.to_json();
    let json = Json::parse(&json).unwrap_or(Json::Null);
    let name = json.as_text().or_else(|| json.entries().first().map(|(name, _)| &**name));
    let mut issue = Issue::new(name.unwrap_or("refused").to_string(), None);
    issue.text = error.text().map(Into::into);
    issues(issue)
}

fn from_rpc<E: OwnError>(error: Error<E>) -> Verdict {
    match error.0 {
        Reason::Own(error) => own(&error),
        Reason::Refused(refusal) => failed(refusal),
    }
}

impl Said<bool> {
    pub fn verdict(&self) -> Verdict {
        yes(self.take())
    }
}

impl Said<Result<(), Issue>> {
    pub fn verdict(&self) -> Verdict {
        self.take().or_else(issues)
    }
}

impl Said<Result<(), Errors>> {
    pub fn verdict(&self) -> Verdict {
        self.take().or_else(issues)
    }
}

impl<E: OwnError> Said<Result<(), Error<E>>> {
    pub fn verdict(&self) -> Verdict {
        self.take().or_else(from_rpc)
    }
}

impl<E: OwnError> Said<Result<bool, Error<E>>> {
    pub fn verdict(&self) -> Verdict {
        self.take().map_or_else(from_rpc, yes)
    }
}

/// An error of the app, with `derive(rpc::Error)`.
pub trait SaysOwn {
    fn verdict(&self) -> Verdict;
}

impl<E: OwnError> SaysOwn for &&Said<Result<(), E>> {
    fn verdict(&self) -> Verdict {
        self.take().or_else(|error| own(&error))
    }
}

/// Any other error: the reason stays in the log of the server.
pub trait SaysFailed {
    fn verdict(&self) -> Verdict;
}

impl<E: std::error::Error> SaysFailed for &Said<Result<(), E>> {
    fn verdict(&self) -> Verdict {
        self.take().or_else(|error| failed(Refusal::internal(error)))
    }
}

/// A text for the person who uses the app.
pub trait SaysText {
    fn verdict(&self) -> Verdict;
}

impl<E: Display> SaysText for Said<Result<(), E>> {
    fn verdict(&self) -> Verdict {
        self.take().or_else(|error| issues(Issue::new("refused", None).text(error.to_string())))
    }
}
