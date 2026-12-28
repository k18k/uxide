//! The folder, its files, and the one that is open.

use std::collections::HashMap;

use uxide::prelude::*;
use uxide::untrack;

const END: &str = ".md";
const FOLDER: &str = "folder";
/// How long after the last letter a file is saved, in milliseconds.
const PAUSE: u32 = 800;

#[derive(Clone, Copy)]
pub struct Shelf {
    pub folder: Signal<Option<UserFolder>>,
    /// The names without their end, the last written first.
    pub notes: Signal<Vec<String>>,
    /// What stands in each file.
    contents: Signal<HashMap<String, String>>,
    pub open: Signal<Option<String>>,
    pub text: Signal<String>,
    /// What the open file has on the disk, as far as this app knows.
    on_disk: Signal<String>,
    /// What another program has written into it while there were changes here.
    pub conflict: Signal<Option<String>>,
    pub error: Signal<Option<String>>,
    pub search: Signal<String>,
    typed: Signal<u32>,
}

fn file(name: &str) -> String {
    format!("{name}{END}")
}

impl Shelf {
    pub fn new() -> Shelf {
        let shelf = Shelf {
            folder: signal(storage::get_json(FOLDER)),
            notes: signal(Vec::new()),
            contents: signal(HashMap::new()),
            open: signal(None),
            text: signal(String::new()),
            on_disk: signal(String::new()),
            conflict: signal(None),
            error: signal(None),
            search: signal(String::new()),
            typed: signal(0),
        };
        // Saves a moment after the last letter.
        effect(move || {
            shelf.text.with(|_| {});
            if !untrack(|| shelf.is_changed()) {
                return;
            }
            let turn = shelf.typed.get_untracked() + 1;
            shelf.typed.set(turn);
            after(PAUSE, move || {
                if shelf.typed.is_alive() && shelf.typed.get_untracked() == turn {
                    shelf.save(|| {});
                }
            });
        });
        shelf
    }

    pub fn is_changed(&self) -> bool {
        self.open.with(Option::is_some) && self.text.with(|text| self.on_disk.with(|on_disk| text != on_disk))
    }

    /// Runs `done` with the answer, or shows what went wrong.
    fn expect<T: 'static>(
        &self,
        call: impl Future<Output = Result<T, String>> + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let error = self.error;
        spawn(async move {
            match call.await {
                Ok(answer) => {
                    error.set(None);
                    done(answer);
                }
                Err(message) => error.set(Some(message)),
            }
        });
    }

    pub async fn choose_folder(self) {
        let Some(folder) = Folders::pick().await else { return };
        self.leave(move || {
            storage::set_json(FOLDER, &folder);
            self.open.set(None);
            self.folder.set(Some(folder));
        });
    }

    /// Saves what is open, then goes on.
    fn leave(&self, then: impl FnOnce() + 'static) {
        if untrack(|| self.is_changed()) { self.save(then) } else { then() }
    }

    /// Looks into the folder again: at the start, and when something has changed there.
    pub fn look(self) {
        let Some(folder) = self.folder.get_untracked() else { return };
        let all = Folders::files(folder.clone(), vec![END.to_string()]).into_future();
        self.expect(all, move |mut files| {
            files.sort_by(|one, other| other.changed.total_cmp(&one.changed));
            let names: Vec<_> =
                files.iter().map(|file| file.name.strip_suffix(END).unwrap_or(&file.name).to_string()).collect();
            self.contents.update(|contents| contents.retain(|name, _| names.contains(name)));
            if self.notes.with_untracked(|notes| *notes != names) {
                self.notes.set(names.clone());
            }
            for name in names {
                let read = Folders::read(folder.clone(), file(&name)).into_future();
                self.expect(read, move |contents| {
                    let text = String::from_utf8_lossy(&contents.0).into_owned();
                    self.found(name, text);
                });
            }
        });
    }

    /// Takes in what stands in a file.
    fn found(&self, name: String, text: String) {
        if self.open.with_untracked(|open| open.as_deref() == Some(name.as_str()))
            && self.on_disk.with_untracked(|on_disk| *on_disk != text)
        {
            if untrack(|| self.is_changed()) && self.text.with_untracked(|own| *own != text) {
                self.conflict.set(Some(text.clone()));
            } else {
                batch(|| {
                    self.on_disk.set(text.clone());
                    self.text.set(text.clone());
                });
            }
        }
        if self.contents.with_untracked(|contents| contents.get(&name) != Some(&text)) {
            self.contents.update(|contents| drop(contents.insert(name, text)));
        }
    }

    pub fn show(self, name: String) {
        self.leave(move || {
            let text = self.contents.with_untracked(|contents| contents.get(&name).cloned().unwrap_or_default());
            batch(|| {
                self.conflict.set(None);
                self.on_disk.set(text.clone());
                self.text.set(text);
                self.open.set(Some(name));
            });
        });
    }

    pub fn save(self, then: impl FnOnce() + 'static) {
        let (Some(folder), Some(name)) = (self.folder.get_untracked(), self.open.get_untracked()) else {
            return then();
        };
        // Somebody has to decide first which one stays.
        if self.conflict.with_untracked(Option::is_some) {
            return;
        }
        let text = self.text.get_untracked();
        let write = Folders::write(folder, file(&name), Bytes(text.clone().into_bytes())).into_future();
        self.expect(write, move |()| {
            if self.open.with_untracked(|open| open.as_ref() == Some(&name)) {
                self.on_disk.set(text.clone());
            }
            self.contents.update(|contents| drop(contents.insert(name, text)));
            then();
        });
    }

    /// Saves at once what waits for the end of the typing.
    pub fn save_changes(self) {
        if untrack(|| self.is_changed()) {
            self.save(|| {});
        }
    }

    /// Ends a conflict: with the text of the other program, or with the one that is here.
    pub fn decide(self, takes_other: bool) {
        let Some(other) = self.conflict.get_untracked() else { return };
        batch(|| {
            self.conflict.set(None);
            self.on_disk.set(other.clone());
            if takes_other {
                self.text.set(other);
            }
        });
        if !takes_other {
            self.save(|| {});
        }
    }

    pub fn create(self) {
        let Some(folder) = self.folder.get_untracked() else { return };
        self.leave(move || {
            let is_free = |name: &String| self.notes.with_untracked(|notes| !notes.contains(name));
            let names = std::iter::once("New note".to_string()).chain((2..).map(|number| format!("New note {number}")));
            let name = names.into_iter().find(is_free).unwrap_or_default();
            let write = Folders::write(folder, file(&name), Bytes::default()).into_future();
            self.expect(write, move |()| {
                self.notes.update(|notes| notes.insert(0, name.clone()));
                self.contents.update(|contents| drop(contents.insert(name.clone(), String::new())));
                self.show(name);
            });
        });
    }

    pub fn rename(self, name: String, new_name: String) {
        let new_name = new_name.trim().to_string();
        let Some(folder) = self.folder.get_untracked().filter(|_| !new_name.is_empty() && new_name != name) else {
            return;
        };
        self.leave(move || {
            let rename = Folders::rename(folder, file(&name), file(&new_name)).into_future();
            self.expect(rename, move |()| {
                batch(|| {
                    self.contents.update(|contents| {
                        let text = contents.remove(&name).unwrap_or_default();
                        contents.insert(new_name.clone(), text);
                    });
                    self.notes.update(|notes| {
                        notes.iter_mut().filter(|own| **own == name).for_each(|own| *own = new_name.clone())
                    });
                    if self.open.with_untracked(|open| open.as_ref() == Some(&name)) {
                        self.open.set(Some(new_name));
                    }
                });
            });
        });
    }

    pub fn remove(self, name: String) {
        let Some(folder) = self.folder.get_untracked() else { return };
        self.expect(Folders::remove(folder, file(&name)).into_future(), move |()| {
            batch(|| {
                if self.open.with_untracked(|open| open.as_ref() == Some(&name)) {
                    self.open.set(None);
                }
                self.notes.update(|notes| notes.retain(|own| *own != name));
            });
        });
    }

    /// The notes that have all the words that are searched for, in their name or in their text.
    pub fn found_notes(&self) -> Vec<String> {
        let words: Vec<_> = self.search.get().split_whitespace().map(str::to_lowercase).collect();
        let mut notes = self.notes.get();
        if !words.is_empty() {
            self.contents.with(|contents| {
                notes.retain(|name| {
                    let text = contents.get(name).map(|text| text.to_lowercase()).unwrap_or_default();
                    let name = name.to_lowercase();
                    words.iter().all(|word| name.contains(word) || text.contains(word))
                });
            });
        }
        notes
    }

    /// The beginning of a note, for the list.
    pub fn beginning(&self, name: &str) -> String {
        self.contents.with(|contents| {
            let text = contents.get(name).map(String::as_str).unwrap_or_default();
            let line =
                text.lines().map(|line| line.trim_start_matches(['#', ' ', '-', '>'])).find(|line| !line.is_empty());
            line.unwrap_or("Empty").chars().take(80).collect()
        })
    }
}
