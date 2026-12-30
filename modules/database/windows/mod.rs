//! SQLite, which is a part of Windows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, mpsc};

use super::sqlite::Connection;
use super::{Rows, Sql};
use crate::module::Reply;
use crate::platform::platform;
use crate::tasks::{MainThread, main_thread};
use crate::windows::Here;

type Answer = Result<Vec<Rows>, String>;
type Work = Box<dyn FnOnce(&mut HashMap<String, Connection>) + Send>;

pub(super) fn run(file: String, steps: Vec<Sql>, reply: Reply<Answer>) {
    let folder = platform().folder(crate::Folder::Data).unwrap_or_default();
    let (home, reply): (MainThread, _) = (main_thread(), Here::new(reply));
    let work: Work = Box::new(move |open| {
        let answer = run_there(folder, file, &steps, open);
        home.run(move || reply(answer));
    });
    /// One thread, so that one call after another gets its turn.
    static WORKER: Mutex<Option<mpsc::Sender<Work>>> = Mutex::new(None);
    let mut worker = WORKER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let worker = worker.get_or_insert_with(|| {
        let (sender, receiver) = mpsc::channel::<Work>();
        std::thread::spawn(move || {
            let mut open = HashMap::new();
            receiver.into_iter().for_each(|work| work(&mut open));
        });
        sender
    });
    // It ends only with the app.
    let _ = worker.send(work);
}

fn run_there(folder: PathBuf, file: String, steps: &[Sql], open: &mut HashMap<String, Connection>) -> Answer {
    if file.is_empty() || file.contains(['/', '\\', ':']) {
        return Err(format!("`{file}` is not a file name"));
    }
    if !open.contains_key(&file) {
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        open.insert(file.clone(), Connection::open(&folder.join(&file).to_string_lossy())?);
    }
    open[&file].run(steps)
}
