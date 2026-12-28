//! Gets patches from the server of the app's author. They are plain files, signed with a
//! key that only the author has, so it does not matter who can write to that server.

use std::cell::Cell;

use serde::Deserialize;

use super::keeper::{self, Notes, Patch};
use super::open;
use crate::platform::platform;
use crate::release::platform_name;
use crate::seals::Seals;
use crate::{Request, Response, Scope, after, app_active, app_info, effect, timestamp, untrack};

/// The file with the name of a base, beside the packages.
#[derive(Deserialize)]
struct Signed {
    /// A [`Note`] as JSON. It is a text, because the signature is for these very letters.
    patch: String,
    signatures: Vec<String>,
}

#[derive(Deserialize)]
struct Note {
    /// The id of the app, so that a patch cannot be taken for another one with the same key.
    app: String,
    package: String,
    fits: String,
    made: u64,
    /// Without one the app goes back to what it was built with.
    file: Option<String>,
    #[serde(default)]
    sha256: String,
}

/// How old an answer may be when the user comes back to the app, in milliseconds.
const FRESH: f64 = 3_600_000.0;

/// Looks for patches once the first screen is there, and when the user comes back.
pub fn begin() {
    let start = || {
        let ((), scope) = Scope::run(|| {
            let last = Cell::new(None::<f64>);
            effect(move || {
                let is_old = last.get().is_none_or(|last| timestamp() - last > FRESH);
                if app_active() && is_old {
                    last.set(Some(timestamp()));
                    untrack(look);
                }
            });
        });
        // It goes on for as long as the app runs.
        std::mem::forget(scope);
    };
    crate::when_launched(move || after(1000, start));
}

/// Each platform has its own folder, so that one of them can get a patch alone.
fn place(carried: &keeper::Carried) -> String {
    format!("{}/{}", carried.url.trim_end_matches('/'), platform_name())
}

/// Asks for a patch of each package.
fn look() {
    let Some(carried) = keeper::carried() else { return };
    let fits = carried.fits;
    for (package, _) in carried.packages {
        let address = format!("{}/{package}/{fits}.json", place(&carried));
        get(address, move |answer| {
            let Ok(Signed { patch, signatures }) = serde_json::from_slice(&answer.body) else {
                return refuse(package, "the note about it cannot be read");
            };
            let keys = carried.keys.lines().map(str::trim).filter(|key| !key.is_empty()).map(str::to_string).collect();
            Seals::fit(patch.clone(), signatures, keys).or(|| false).then(move |is_ours| {
                if is_ours {
                    take(package, fits, &patch)
                } else {
                    refuse(package, "it is not signed with a key of this app")
                }
            });
        });
    }
}

/// Without the headers of the app, which can have a token for another server.
fn get(address: String, done: impl FnOnce(Response) + 'static) {
    let request = Request::get(address).header("Cache-Control", "no-cache");
    platform().http(
        request,
        Box::new(move |answer| {
            // There is no patch, or no connection: both are usual.
            if let Ok(answer) = answer
                && answer.status == 200
            {
                done(answer);
            }
        }),
    );
}

fn refuse(package: &str, why: &str) {
    eprintln!("uxide: a patch of `{package}` is not used: {why}");
}

/// A note that is really from the author.
fn take(package: &'static str, fits: &str, note: &str) {
    let Some(carried) = keeper::carried() else { return };
    let Ok(Note { app, package: own, fits: wanted, made, file, sha256 }) = serde_json::from_str(note) else {
        return refuse(package, "the note about it cannot be read");
    };
    if app != app_info().id || own != package || wanted != fits {
        return refuse(package, "it is for another app");
    }
    let is_known = move |notes: &Notes| {
        made <= carried.time() || notes.bad.contains(&made) || notes.patches.iter().any(|patch| patch.made >= made)
    };
    // An old note may be sent again, by a slow server or by somebody who wants an old mistake back.
    if is_known(&Notes::read(package)) {
        return;
    }
    let Some(file) = file else { return keep(package, Patch { made, file: None, sha256 }) };
    // Only a name, so that it cannot lead anywhere else.
    if file.contains(['/', '\\']) {
        return refuse(package, "its file has a wrong name");
    }
    let Some(folder) = keeper::folder() else { return };
    // A patch names every package of the app, also those in which nothing has changed.
    if let Some(same) = Notes::read(package).with(&sha256).filter(|file| folder.join(file).is_file()) {
        return keep(package, Patch { made, file: Some(same), sha256 });
    }
    let (new, copy) = (folder.join(format!("{package}.wasm.new")), folder.join(format!("{package}.wasm.own")));
    let own = carried.packages.iter().find(|(name, _)| *name == package).map_or(&[][..], |(_, bytes)| bytes);
    if std::fs::write(&copy, own).is_err() {
        return refuse(package, "there is no room for it");
    }
    let address = format!("{}/{package}/{file}", place(&carried));
    Seals::hash(copy.display().to_string()).or(String::new).then(move |hash| {
        let _ = std::fs::remove_file(&copy);
        if !hash.is_empty() && hash.eq_ignore_ascii_case(&sha256) {
            // Without a file the package runs that the app was built with.
            if !is_known(&Notes::read(package)) {
                keep(package, Patch { made, file: None, sha256 });
            }
            return;
        }
        get(address, move |answer| {
            let name = format!("{package}-{made}.wasm");
            if std::fs::write(&new, &answer.body).is_err() {
                return refuse(package, "there is no room for it");
            }
            Seals::hash(new.display().to_string()).or(String::new).then(move |hash| {
                if hash.is_empty() || !hash.eq_ignore_ascii_case(&sha256) {
                    return refuse(package, "its file has been changed on the way");
                }
                // Better to know now than at the next start.
                if let Err(why) = open(&answer.body) {
                    return refuse(package, &why);
                }
                // Another answer may have been faster.
                if !is_known(&Notes::read(package)) && std::fs::rename(&new, folder.join(&name)).is_ok() {
                    keep(package, Patch { made, file: Some(name), sha256 });
                }
            });
        });
    });
}

fn keep(package: &str, patch: Patch) {
    let mut notes = Notes::read(package);
    let built = keeper::carried().map_or(0, |carried| carried.time());
    let runs = |notes: &Notes| notes.newest(built).and_then(|patch| patch.file.clone());
    let before = runs(&notes);
    notes.patches.push(patch);
    // The one before it stays, in case that the new one fails.
    let good: Vec<Patch> = notes.patches.iter().filter(|patch| !notes.bad.contains(&patch.made)).cloned().collect();
    let kept = good[good.len().saturating_sub(3)..].to_vec();
    // Two patches can have the same file.
    let is_gone = |file: &&String| !kept.iter().any(|patch| patch.file.as_ref() == Some(*file));
    if let Some(folder) = keeper::folder() {
        for file in notes.patches.iter().filter_map(|patch| patch.file.as_ref()).filter(is_gone) {
            let _ = std::fs::remove_file(folder.join(file));
        }
    }
    notes.patches = kept;
    notes.write(package);
    // Nobody has to be asked to load what runs already.
    if runs(&notes) != before {
        keeper::has_come();
    }
}
