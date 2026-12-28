//! What is on the desk: the request that is being written, its answer, and what is kept for later.

use serde::{Deserialize, Serialize};
use uxide::prelude::*;
use uxide::{now, untrack};

use crate::model::{AuthKind, BodyKind, Draft, Pair};

/// A request that was sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Past {
    pub draft: Draft,
    /// Nothing if the server did not answer.
    pub status: Option<u16>,
    /// In milliseconds since 1970.
    pub at: f64,
}

#[derive(Clone, PartialEq)]
pub struct Answer {
    pub response: Response,
    pub milliseconds: f64,
}

#[derive(Clone, PartialEq)]
pub enum Outcome {
    Nothing,
    Waiting,
    Answered(Answer),
    Failed(String),
}

/// Pairs with a number each, so that a row keeps its fields while others come and go.
pub type Pairs = Signal<Vec<(u64, Pair)>>;

#[derive(Clone, Copy)]
pub struct Desk {
    pub id: Signal<u64>,
    pub name: Signal<String>,
    pub method: Signal<String>,
    pub url: Signal<String>,
    pub params: Pairs,
    pub headers: Pairs,
    pub auth: Signal<AuthKind>,
    pub user: Signal<String>,
    /// The token or the password.
    pub secret: Signal<String>,
    pub body_kind: Signal<BodyKind>,
    pub body: Signal<String>,
    pub outcome: Signal<Outcome>,
    sending: Signal<Option<Sending>>,
    pub saved: Signal<Vec<Draft>>,
    pub past: Signal<Vec<Past>>,
    pub variables: Signal<Vec<Pair>>,
}

/// How many requests the history keeps.
const PAST: usize = 100;

/// A signal that is in the storage of the app too.
fn kept<T: Clone + Serialize + serde::de::DeserializeOwned + 'static>(key: &'static str) -> Signal<Vec<T>> {
    let values = signal(storage::get_json::<Vec<T>>(key).unwrap_or_default());
    effect(move || values.with(|values| storage::set_json(key, values)));
    values
}

fn secret_of(id: u64) -> String {
    format!("request-{id}")
}

/// With numbers, and an empty pair at the end to write the next one into.
pub fn numbered(pairs: Vec<Pair>) -> Vec<(u64, Pair)> {
    let mut pairs: Vec<_> = pairs.into_iter().map(|pair| (next_id(), pair)).collect();
    pairs.push((next_id(), Pair { on: true, ..Pair::default() }));
    pairs
}

// Clippy does not see the `const` in what the macro makes for Android.
#[cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]
pub fn next_id() -> u64 {
    thread_local! {
        static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// Without the empty ones.
pub fn written(pairs: &[(u64, Pair)]) -> Vec<Pair> {
    let is_written = |pair: &&Pair| !pair.name.is_empty() || !pair.value.is_empty();
    pairs.iter().map(|(_, pair)| pair).filter(is_written).cloned().collect()
}

impl Desk {
    pub fn new() -> Desk {
        Desk {
            id: signal(0),
            name: signal(String::new()),
            method: signal("GET".to_string()),
            url: signal(String::new()),
            params: signal(numbered(Vec::new())),
            headers: signal(numbered(Vec::new())),
            auth: signal(AuthKind::None),
            user: signal(String::new()),
            secret: signal(String::new()),
            body_kind: signal(BodyKind::None),
            body: signal(String::new()),
            outcome: signal(Outcome::Nothing),
            sending: signal(None),
            saved: kept("saved"),
            past: kept("past"),
            variables: kept("variables"),
        }
    }

    pub fn draft(&self) -> Draft {
        Draft {
            id: self.id.get(),
            name: self.name.get(),
            method: self.method.get(),
            url: self.url.get(),
            params: self.params.with(|pairs| written(pairs)),
            headers: self.headers.with(|pairs| written(pairs)),
            auth: self.auth.get(),
            user: self.user.get(),
            body_kind: self.body_kind.get(),
            body: self.body.get(),
        }
    }

    /// Puts a request on the desk, in place of what is there.
    pub fn open(&self, draft: Draft, secret: Option<String>) {
        self.stop();
        batch(|| {
            self.id.set(draft.id);
            self.name.set(draft.name);
            self.method.set(draft.method);
            self.url.set(draft.url);
            self.params.set(numbered(draft.params));
            self.headers.set(numbered(draft.headers));
            self.auth.set(draft.auth);
            self.user.set(draft.user);
            self.body_kind.set(draft.body_kind);
            self.body.set(draft.body);
            self.outcome.set(Outcome::Nothing);
            self.secret.set(secret.clone().unwrap_or_default());
        });
        if secret.is_none() && draft.auth != AuthKind::None && draft.id != 0 {
            let desk = *self;
            Secrets::get(secret_of(draft.id)).then(move |secret| {
                // Somebody can have opened another one since.
                if desk.id.get_untracked() == draft.id {
                    desk.secret.set(secret.unwrap_or_default());
                }
            });
        }
    }

    pub fn clear(&self) {
        self.open(Draft { method: "GET".to_string(), ..Draft::default() }, None);
    }

    pub fn save(&self) {
        let mut draft = untrack(|| self.draft());
        if draft.id == 0 {
            draft.id = self.saved.with_untracked(|saved| saved.iter().map(|draft| draft.id).max().unwrap_or(0) + 1);
            self.id.set(draft.id);
        }
        if draft.auth == AuthKind::None {
            Secrets::remove(secret_of(draft.id)).run();
        } else {
            Secrets::set(secret_of(draft.id), self.secret.get_untracked()).run();
        }
        self.saved.update(|saved| match saved.iter_mut().find(|own| own.id == draft.id) {
            Some(own) => *own = draft,
            None => saved.push(draft),
        });
    }

    pub fn delete(&self, id: u64) {
        self.saved.update(|saved| saved.retain(|draft| draft.id != id));
        Secrets::remove(secret_of(id)).run();
        if self.id.get_untracked() == id {
            self.id.set(0);
        }
    }

    pub fn request(&self) -> Result<Request, String> {
        untrack(|| self.variables.with(|variables| self.draft().request(&self.secret.get(), variables)))
    }

    pub fn is_waiting(&self) -> bool {
        self.outcome.with(|outcome| matches!(outcome, Outcome::Waiting))
    }

    pub fn send(&self) {
        self.stop();
        let request = match self.request() {
            Ok(request) => request,
            Err(error) => return self.outcome.set(Outcome::Failed(error)),
        };
        self.outcome.set(Outcome::Waiting);
        let (desk, draft, start) = (*self, untrack(|| self.draft()), now());
        let sending = request.start(move |answer| {
            let milliseconds = now() - start;
            let status = answer.as_ref().ok().map(|answer| answer.status);
            desk.past.update(|past| {
                past.insert(0, Past { draft, status, at: timestamp() });
                past.truncate(PAST);
            });
            desk.outcome.set(match answer {
                Ok(response) => Outcome::Answered(Answer { response, milliseconds }),
                Err(error) => Outcome::Failed(error),
            });
        });
        self.sending.set(Some(sending));
    }

    pub fn stop(&self) {
        if let Some(sending) = self.sending.get_untracked() {
            sending.cancel();
            self.sending.set(None);
        }
        if untrack(|| self.is_waiting()) {
            self.outcome.set(Outcome::Nothing);
        }
    }
}
