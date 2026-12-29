//! Which version of a package runs: the one that the app was built with, or a patch. A
//! patch that fails before it has shown that it works gives its place to the version
//! before it, and never runs again.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Base, Version, open, own};
use crate::patches::inside::{News, tell};
use crate::{AppState, Scope, after, app_state, effect};

/// What an app was built with. `#[uxide::main]` hands it over.
#[derive(Clone, Copy)]
pub struct Carried {
    pub packages: &'static [(&'static str, &'static [u8])],
    /// When, in seconds since 1970. Only a patch that was made later is newer.
    pub made: &'static str,
    /// Which release this is, by what a patch has to fit. Empty while developing.
    pub fits: &'static str,
    /// Where patches come from.
    pub url: &'static str,
    /// The public keys of who may make them, one in each line.
    pub keys: &'static str,
}

/// A patch works if it has run for so long, or if the user has left the app before.
const PROOF: u32 = 5000;
/// The app may end for another reason while a patch is new, such as an empty battery.
const TRIES: u32 = 2;
/// A patch that has worked may still end the app again and again.
const CRASHES: u32 = 3;

/// What is written down about one package.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Notes {
    /// The newest last. Without a file it takes all others back.
    #[serde(default)]
    pub patches: Vec<Patch>,
    /// The one that was started and has not proved itself, and how often.
    #[serde(default)]
    trying: Option<(u64, u32)>,
    #[serde(default)]
    pub bad: Vec<u64>,
    /// How often this one has ended the app.
    #[serde(default)]
    crashes: Option<(u64, u32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    /// When it was made: also its name.
    pub made: u64,
    pub file: Option<String>,
    /// What the author has signed. Empty for one that an older version of Uxide has loaded.
    #[serde(default)]
    pub sha256: String,
}

thread_local! {
    static CARRIED: Cell<Option<Carried>> = const { Cell::new(None) };
    static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Called before the app is launched.
pub fn carry(carried: Carried) {
    CARRIED.set(Some(carried));
    super::listen_to_the_app();
    if !carried.url.is_empty() && !carried.fits.is_empty() {
        super::fetch::begin();
    }
}

pub fn carried() -> Option<Carried> {
    CARRIED.get()
}

impl Carried {
    pub fn time(&self) -> u64 {
        self.made.trim().parse().unwrap_or(0)
    }
}

/// For tests, which start the same app several times.
#[doc(hidden)]
pub fn keep_in(folder: PathBuf) {
    FOLDER.set(Some(folder));
}

pub fn folder() -> Option<PathBuf> {
    let folder = FOLDER.with_borrow(Clone::clone).or_else(|| Some(crate::data_dir()?.join("uxide-patches")))?;
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

impl Notes {
    pub fn read(package: &str) -> Notes {
        let text = folder().and_then(|folder| std::fs::read_to_string(folder.join(format!("{package}.json"))).ok());
        text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// In one step, so that there is never half a file.
    pub fn write(&self, package: &str) {
        let Some(folder) = folder() else { return };
        let (new, own) = (folder.join(format!("{package}.json.new")), folder.join(format!("{package}.json")));
        let text = serde_json::to_string(self).unwrap_or_default();
        if std::fs::write(&new, text).is_ok() {
            let _ = std::fs::rename(new, own);
        }
    }

    /// The file of the good patch with this content, which need not be loaded again.
    pub fn with(&self, sha256: &str) -> Option<String> {
        let fits = |patch: &&Patch| {
            !patch.sha256.is_empty() && patch.sha256.eq_ignore_ascii_case(sha256) && !self.bad.contains(&patch.made)
        };
        self.patches.iter().find(fits)?.file.clone()
    }

    /// The newest that is newer than the app itself and has not failed.
    pub fn newest(&self, carried: u64) -> Option<&Patch> {
        let fits = |patch: &&Patch| patch.made > carried && !self.bad.contains(&patch.made);
        self.patches.iter().filter(fits).max_by_key(|patch| patch.made)
    }

    fn give_up(&mut self, made: u64) {
        self.trying = None;
        if !self.bad.contains(&made) {
            self.bad.push(made);
        }
    }
}

/// Finds the version to run, and gets it ready.
fn choose(package: &str, carried: Carried) -> Option<(super::Door, Option<u64>)> {
    let mut notes = Notes::read(package);
    if let Some((made, times)) = notes.trying
        && times >= TRIES
    {
        eprintln!(
            "uxide: the patch {made} of `{package}` has ended the app before it worked, so it is not used any more"
        );
        notes.give_up(made);
    }
    let found = loop {
        let Some(Patch { made, file: Some(file), .. }) = notes.newest(carried.time()).cloned() else { break None };
        // Written down before anything of it runs.
        let times = notes.trying.filter(|(own, _)| *own == made).map_or(0, |(_, times)| times);
        notes.trying = Some((made, times + 1));
        notes.write(package);
        let bytes = folder().and_then(|folder| std::fs::read(folder.join(file)).ok());
        let ready = bytes.ok_or("its file is gone".to_string()).and_then(|bytes| {
            let door = open(&bytes)?;
            own::has_all(package, &door.components())?;
            Ok(door)
        });
        match ready {
            Ok(door) => break Some((door, Some(made))),
            Err(why) => {
                eprintln!("uxide: the patch {made} of `{package}` is not used: {why}");
                notes.give_up(made);
                notes.write(package);
            }
        }
    };
    if found.is_some() {
        return found;
    }
    notes.trying = None;
    notes.write(package);
    let (_, bytes) = carried.packages.iter().find(|(name, _)| *name == package)?;
    match open(bytes) {
        Ok(door) => Some((door, None)),
        Err(why) => {
            crate::platform::platform()
                .show_error(&format!("The package `{package}` of this app does not fit it: {why}"));
            None
        }
    }
}

/// The package that a component is in, started when the first one is shown. `None` means
/// that the component compiled into the app has to do.
pub fn package(name: &str) -> Option<Base> {
    if let Some(running) = own::installed(name) {
        return Some(running);
    }
    let (door, made) = choose(name, CARRIED.get()?)?;
    let base = Base::from(door);
    base.is_version(Version { package: name.to_string(), made, has_worked: Cell::new(made.is_none()) });
    own::keep(name, &base);
    prove(&base);
    Some(base)
}

/// Watches a patch until it has shown that it works.
fn prove(base: &Base) {
    let Some(made) = base.unproven() else { return };
    let watched = base.clone();
    let works = move || {
        if watched.unproven() == Some(made) && watched.closed().is_none() {
            watched.has_worked();
        }
    };
    after(PROOF, works.clone());
    // For as long as the app runs, and it does something only once.
    let ((), scope) = Scope::run(|| {
        let first = Cell::new(true);
        effect(move || {
            let state = app_state();
            if !first.replace(false) && state != AppState::Active {
                works();
            }
        });
    });
    std::mem::forget(scope);
}

pub fn note_that_it_works(package: &str, made: u64) {
    let mut notes = Notes::read(package);
    if notes.trying.is_some_and(|(own, _)| own == made) {
        notes.trying = None;
        notes.write(package);
    }
}

/// A package has ended with a panic. A patch that is new gives its place to the version
/// before it, and the user goes on; in one that has worked it is as in any other app.
pub fn failed(base: &Base, message: &str) {
    let Some((package, made)) = base.version() else {
        // Somebody is writing this app, and reads what is wrong with it.
        if base.0.preview.is_some() {
            crate::platform::platform().show_error(message);
        }
        return;
    };
    if let Some(new) = base.unproven() {
        eprintln!("uxide: the patch {new} of `{package}` failed at its start and is not used any more: {message}");
        crate::crashes::panicked(&format!("the patch {new} of `{package}` failed at its start: {message}"));
        crate::crashes::survived();
        let mut notes = Notes::read(&package);
        notes.give_up(new);
        notes.write(&package);
        // Not here: the old version is still in the middle of something.
        let base = base.clone();
        after(0, move || renew(&base, &package));
        return;
    }
    if let Some(made) = made {
        let mut notes = Notes::read(&package);
        let times = notes.crashes.filter(|(own, _)| *own == made).map_or(1, |(_, times)| times + 1);
        notes.crashes = Some((made, times));
        if times >= CRASHES {
            notes.give_up(made);
        }
        notes.write(&package);
    }
    crate::crashes::panicked(message);
    if cfg!(any(target_os = "ios", target_os = "android")) && !cfg!(debug_assertions) {
        // What is on the screen belongs to a part of the app that is gone.
        std::process::abort();
    }
    crate::platform::platform().show_error(message);
}

/// Puts the version that should run in the place of the one that does.
fn renew(base: &Base, package: &str) {
    let Some((door, made)) = CARRIED.get().and_then(|carried| choose(package, carried)) else { return };
    base.is_version(Version { package: package.to_string(), made, has_worked: Cell::new(made.is_none()) });
    base.put_in(door);
    prove(base);
}

pub fn has_come() {
    News::PatchReady(true).hear();
    tell(|| News::PatchReady(true));
}

/// Goes on with the newest versions.
pub fn renew_all() {
    // The tap that asks for it may come from a component that is replaced.
    after(0, || {
        for (package, base) in own::all_installed() {
            renew(&base, &package);
        }
    });
}
