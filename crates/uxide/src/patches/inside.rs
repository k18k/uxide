//! What the two halves of a patchable app need of the inside of Uxide: the app itself, and
//! a package with some of its components. Both have all of this code, each with a memory
//! of its own, so what one of them learns has to be told to the other.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::language::Words;
use crate::module::{Cancel, NativeCall};
use crate::{platform as phone, query, release};

pub use crate::header::begin_screen;
pub use crate::platform::platform;
pub use crate::returns::{Here, here, in_place, next_is, place, returned};
pub use crate::sheets::close_by_user;
pub use crate::visits::visited;

/// Something that every part of the app has to know.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// What goes with every request to the app's server.
    Requests {
        base_url: String,
        headers: Vec<(String, String)>,
        may_be_unencrypted: bool,
    },
    /// The file of `load_flags`.
    Flags(Value),
    /// Cached answers whose keys begin like this are out of date.
    Stale(String),
    /// Nothing cached counts any more.
    Cleared,
    Words([String; 5]),
    Languages(Vec<String>),
    /// The user has answered a question about a permission.
    Permissions,
    /// Whether the user wants less motion.
    LessMotion(bool),
    /// Whether a patch waits.
    #[cfg(feature = "patchable")]
    PatchReady(bool),
    /// A package asks for it.
    #[cfg(feature = "patchable")]
    ApplyPatch,
}

type Tell = Rc<dyn Fn(News)>;
type Merge = Rc<dyn Fn(NativeCall) -> Cancel>;

thread_local! {
    static TOLD: RefCell<Option<Tell>> = const { RefCell::new(None) };
    static MERGE: RefCell<Option<Merge>> = const { RefCell::new(None) };
    static ELSEWHERE: Cell<Option<Elsewhere>> = const { Cell::new(None) };
}

/// Hears what this half learns by itself, and not what [`News::hear`] tells it.
pub fn on_news(tell: impl Fn(News) + 'static) {
    TOLD.set(Some(Rc::new(tell)));
}

pub(crate) fn tell(news: impl FnOnce() -> News) {
    let told = TOLD.with_borrow(Clone::clone);
    if let Some(told) = told {
        told(news());
    }
}

/// Everything there is to know for a half that has just started.
pub fn all_news() -> Vec<News> {
    let languages = crate::language::offered();
    let mut all = vec![phone::requests()];
    all.extend((!languages.is_empty()).then_some(News::Languages(languages)));
    all.extend(crate::language::own_words().map(|words| News::Words(texts(words))));
    all.extend(release::known().map(News::Flags));
    all.extend(crate::reactive::untrack(crate::reduced_motion).then_some(News::LessMotion(true)));
    #[cfg(feature = "patchable")]
    all.push(News::PatchReady(super::offer::is_ready()));
    all
}

pub(crate) fn texts(words: Words) -> [String; 5] {
    let Words { back, cancel, ok, move_up, move_down } = words;
    [back, cancel, ok, move_up, move_down]
}

impl News {
    /// Takes it as its own, without telling anybody.
    pub fn hear(self) {
        match self {
            News::Requests { base_url, headers, may_be_unencrypted } => {
                phone::hear_requests(base_url, headers, may_be_unencrypted);
            }
            News::Flags(all) => release::hear(all),
            News::Stale(prefix) => query::make_stale(&prefix),
            News::Cleared => query::clear(),
            News::Words([back, cancel, ok, move_up, move_down]) => {
                crate::language::hear_words(Words { back, cancel, ok, move_up, move_down });
            }
            News::Languages(all) => crate::language::offer(all),
            News::Permissions => crate::permissions::look_again(),
            News::LessMotion(less) => crate::window::hear_reduced_motion(less),
            #[cfg(feature = "patchable")]
            News::PatchReady(is_ready) => super::offer::hear(is_ready),
            #[cfg(all(feature = "patchable", not(target_family = "wasm")))]
            News::ApplyPatch => super::offer::apply(),
            #[cfg(all(feature = "patchable", target_family = "wasm"))]
            News::ApplyPatch => {}
        }
    }

    pub fn write(&self) -> String {
        let (kind, about) = match self {
            News::Requests { base_url, headers, may_be_unencrypted } => {
                ("requests", json!([base_url, headers, may_be_unencrypted]))
            }
            News::Flags(all) => ("flags", all.clone()),
            News::Stale(prefix) => ("stale", json!(prefix)),
            News::Cleared => ("cleared", Value::Null),
            News::Words(words) => ("words", json!(words)),
            News::Languages(all) => ("languages", json!(all)),
            News::Permissions => ("permissions", Value::Null),
            News::LessMotion(less) => ("less_motion", json!(less)),
            #[cfg(feature = "patchable")]
            News::PatchReady(is_ready) => ("patch_ready", json!(is_ready)),
            #[cfg(feature = "patchable")]
            News::ApplyPatch => ("apply_patch", Value::Null),
        };
        json!([kind, about]).to_string()
    }

    pub fn read(text: &str) -> Option<News> {
        let (kind, about): (String, Value) = serde_json::from_str(text).ok()?;
        fn as_it_was<T: serde::de::DeserializeOwned>(about: Value) -> Option<T> {
            serde_json::from_value(about).ok()
        }
        Some(match kind.as_str() {
            "requests" => {
                let (base_url, headers, may_be_unencrypted) = as_it_was(about)?;
                News::Requests { base_url, headers, may_be_unencrypted }
            }
            "flags" => News::Flags(about),
            "stale" => News::Stale(as_it_was(about)?),
            "cleared" => News::Cleared,
            "words" => News::Words(as_it_was(about)?),
            "languages" => News::Languages(as_it_was(about)?),
            "permissions" => News::Permissions,
            "less_motion" => News::LessMotion(as_it_was(about)?),
            #[cfg(feature = "patchable")]
            "patch_ready" => News::PatchReady(as_it_was(about)?),
            #[cfg(feature = "patchable")]
            "apply_patch" => News::ApplyPatch,
            _ => return None,
        })
    }
}

/// Lets somebody look at the calls of native code before they go to the platform.
pub fn merge_calls(merge: impl Fn(NativeCall) -> Cancel + 'static) {
    MERGE.set(Some(Rc::new(merge)));
}

pub(crate) fn native_call(call: NativeCall) -> Cancel {
    let merge = MERGE.with_borrow(Clone::clone);
    match merge {
        Some(merge) => merge(call),
        None => platform().native_call(call),
    }
}

/// What a package asks about the screens. The app itself knows what lies over what, also
/// where the package had nothing to do with it.
#[derive(Clone, Copy)]
pub struct Elsewhere {
    /// Opens an address of the app's routes.
    pub open: fn(&str),
    /// Whether nothing lies over the screen with this number.
    pub is_on_top: fn(u64) -> bool,
    /// From now on [`returned`] has to be called for this screen.
    pub wants_returns: fn(u64),
    /// From now on [`visited`] has to be called.
    pub wants_visits: fn(),
    /// The address, and the route of it, that the app shows while no screen is open.
    pub is_at: fn(&str, &str),
    /// A number for a stack or a tab, which the app itself can find again.
    pub fresh: fn() -> u64,
}

/// Makes this half the package.
pub fn screens_are(elsewhere: Elsewhere) {
    ELSEWHERE.set(Some(elsewhere));
}

pub(crate) fn elsewhere() -> Option<Elsewhere> {
    ELSEWHERE.get()
}

pub fn is_at(address: &str) {
    crate::router::is_at(address);
}

/// Native code knows sockets and players by numbers, so two halves must not use the same.
pub fn count_from(first: u32) {
    crate::sockets::count_from(first);
    crate::media::count_from(first);
}
