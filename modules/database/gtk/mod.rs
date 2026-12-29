//! SQLite. The library is there wherever libsoup is, which needs it too.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use uxide::gtk::gtk4;

use gtk4::glib;

use super::sqlite::Connection;
use super::{Rows, Sql};
use crate::module::Reply;
use crate::platform::platform;

pub(super) fn run(file: String, steps: Vec<Sql>, reply: Reply<Result<Vec<Rows>, String>>) {
    thread_local! {
        /// One thread, so that one call after another gets its turn.
        static WORKER: OnceCell<glib::ThreadPool> = const { OnceCell::new() };
    }
    let folder = platform().folder(crate::Folder::Data).unwrap_or_default();
    let work = move || run_there(folder, file, &steps);
    let answer = WORKER.with(|worker| {
        let worker = worker.get_or_init(|| glib::ThreadPool::exclusive(1).expect("a thread for the database"));
        worker.push_future(work)
    });
    glib::spawn_future_local(async move {
        reply(match answer {
            Ok(answer) => answer.await.unwrap_or_else(|_| Err("the database has stopped".to_string())),
            Err(error) => Err(error.message().to_string()),
        });
    });
}

fn run_there(folder: PathBuf, file: String, steps: &[Sql]) -> Result<Vec<Rows>, String> {
    static OPEN: Mutex<Option<HashMap<String, Connection>>> = Mutex::new(None);
    if file.is_empty() || file.contains('/') {
        return Err(format!("`{file}` is not a file name"));
    }
    let mut open = OPEN.lock().map_err(|error| error.to_string())?;
    let open = open.get_or_insert_default();
    if !open.contains_key(&file) {
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        open.insert(file.clone(), Connection::open(&folder.join(&file).to_string_lossy())?);
    }
    open[&file].run(steps)
}
