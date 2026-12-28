//! SQLite. The library is there wherever libsoup is, which needs it too.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Mutex;

use uxide::linux::gtk4;

use gtk4::glib;
use serde_json::Value;

use super::{Rows, Sql};
use crate::bytes::Bytes;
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

#[repr(C)]
struct Sqlite {
    _opaque: [u8; 0],
}

#[repr(C)]
struct Prepared {
    _opaque: [u8; 0],
}

const ROW: c_int = 100;
const DONE: c_int = 101;

#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(file: *const c_char, database: *mut *mut Sqlite, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(database: *mut Sqlite) -> c_int;
    fn sqlite3_errmsg(database: *mut Sqlite) -> *const c_char;
    fn sqlite3_busy_timeout(database: *mut Sqlite, milliseconds: c_int) -> c_int;
    fn sqlite3_get_autocommit(database: *mut Sqlite) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut Sqlite,
        sql: *const c_char,
        length: c_int,
        statement: *mut *mut Prepared,
        rest: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut Prepared) -> c_int;
    fn sqlite3_finalize(statement: *mut Prepared) -> c_int;
    fn sqlite3_bind_null(statement: *mut Prepared, index: c_int) -> c_int;
    fn sqlite3_bind_int64(statement: *mut Prepared, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_double(statement: *mut Prepared, index: c_int, value: f64) -> c_int;
    fn sqlite3_bind_text(
        statement: *mut Prepared,
        index: c_int,
        value: *const c_char,
        length: c_int,
        free: *const c_void,
    ) -> c_int;
    fn sqlite3_bind_blob(
        statement: *mut Prepared,
        index: c_int,
        value: *const c_void,
        length: c_int,
        free: *const c_void,
    ) -> c_int;
    fn sqlite3_bind_zeroblob(statement: *mut Prepared, index: c_int, length: c_int) -> c_int;
    fn sqlite3_column_count(statement: *mut Prepared) -> c_int;
    fn sqlite3_column_type(statement: *mut Prepared, index: c_int) -> c_int;
    fn sqlite3_column_int64(statement: *mut Prepared, index: c_int) -> i64;
    fn sqlite3_column_double(statement: *mut Prepared, index: c_int) -> f64;
    fn sqlite3_column_blob(statement: *mut Prepared, index: c_int) -> *const c_void;
    fn sqlite3_column_bytes(statement: *mut Prepared, index: c_int) -> c_int;
}

struct Connection(*mut Sqlite);

// SAFETY: it is opened for use by several threads one at a time, and stands behind a lock.
unsafe impl Send for Connection {}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: `open` has opened it, and nobody uses it any more.
        unsafe { sqlite3_close_v2(self.0) };
    }
}

impl Connection {
    fn open(path: &str) -> Result<Connection, String> {
        const READ_WRITE: c_int = 2;
        const CREATE: c_int = 4;
        const ONE_AT_A_TIME: c_int = 0x8000;
        let (path, mut database) = (CString::new(path).map_err(|error| error.to_string())?, null_mut());
        // SAFETY: the path is a C string, and `database` takes the pointer.
        let status = unsafe {
            sqlite3_open_v2(path.as_ptr(), &mut database, READ_WRITE | CREATE | ONE_AT_A_TIME, std::ptr::null())
        };
        // Also after an error, which it can tell about and has to be closed for.
        let connection = Connection(database);
        if status != 0 {
            return Err(connection.error());
        }
        // SAFETY: the connection is open. A second window of the app may be writing.
        unsafe { sqlite3_busy_timeout(connection.0, 5000) };
        Ok(connection)
    }

    fn error(&self) -> String {
        if self.0.is_null() {
            return "there is not enough memory".to_string();
        }
        // SAFETY: SQLite returns a C string that is valid until its next call.
        unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) }.to_string_lossy().into_owned()
    }

    /// Runs the statements in one transaction, and returns the rows of each.
    fn run(&self, steps: &[Sql]) -> Result<Vec<Rows>, String> {
        self.step("BEGIN", &[])?;
        let answers: Result<Vec<_>, _> = steps.iter().map(|step| self.step(&step.text, &step.values)).collect();
        let answers = answers.and_then(|answers| self.step("COMMIT", &[]).map(|_| answers));
        // SAFETY: the connection is open. Some errors have ended the transaction already.
        if answers.is_err() && unsafe { sqlite3_get_autocommit(self.0) } == 0 {
            let _ = self.step("ROLLBACK", &[]);
        }
        answers
    }

    fn step(&self, sql: &str, values: &[Value]) -> Result<Rows, String> {
        struct Statement(*mut Prepared);
        impl Drop for Statement {
            fn drop(&mut self) {
                // SAFETY: SQLite has made it, and takes null as well.
                unsafe { sqlite3_finalize(self.0) };
            }
        }
        let mut statement = Statement(null_mut());
        // SAFETY: the text is valid for the length given with it, and `statement` takes the pointer.
        let status = unsafe {
            sqlite3_prepare_v2(self.0, sql.as_ptr().cast(), sql.len() as c_int, &mut statement.0, null_mut())
        };
        if status != 0 {
            return Err(self.error());
        }
        if statement.0.is_null() {
            // Only a comment, or nothing.
            return Ok(Rows(Vec::new()));
        }
        for (index, value) in values.iter().enumerate() {
            if self.bind(statement.0, index as c_int + 1, value) != 0 {
                return Err(self.error());
            }
        }
        let mut rows = Vec::new();
        loop {
            // SAFETY: the statement is prepared, and used by this thread alone.
            match unsafe { sqlite3_step(statement.0) } {
                ROW => {
                    // SAFETY: as above.
                    let count = unsafe { sqlite3_column_count(statement.0) };
                    rows.push((0..count).map(|index| column(statement.0, index)).collect());
                }
                DONE => return Ok(Rows(rows)),
                _ => return Err(self.error()),
            }
        }
    }

    fn bind(&self, statement: *mut Prepared, index: c_int, value: &Value) -> c_int {
        /// Tells SQLite to make its own copy.
        const COPY: *const c_void = usize::MAX as *const c_void;
        let bytes = value.is_object().then(|| serde_json::from_value::<Bytes>(value.clone()).unwrap_or_default().0);
        // SAFETY: the statement is prepared, and the pointers are valid for the lengths given with
        // them during the call, in which SQLite copies them.
        unsafe {
            match (value, bytes) {
                (Value::Null, _) => sqlite3_bind_null(statement, index),
                // A null pointer or a dangling one of an empty vector would store NULL.
                (_, Some(bytes)) if bytes.is_empty() => sqlite3_bind_zeroblob(statement, index, 0),
                (_, Some(bytes)) => {
                    sqlite3_bind_blob(statement, index, bytes.as_ptr().cast(), bytes.len() as c_int, COPY)
                }
                (Value::Number(number), _) => match number.as_i64() {
                    Some(number) => sqlite3_bind_int64(statement, index, number),
                    None => sqlite3_bind_double(statement, index, number.as_f64().unwrap_or_default()),
                },
                (Value::String(text), _) => bind_text(statement, index, text, COPY),
                (other, _) => bind_text(statement, index, &other.to_string(), COPY),
            }
        }
    }
}

/// # Safety
///
/// The statement must be prepared.
unsafe fn bind_text(statement: *mut Prepared, index: c_int, text: &str, copy: *const c_void) -> c_int {
    // SAFETY: the text is valid for the length given with it, and SQLite copies it.
    unsafe { sqlite3_bind_text(statement, index, text.as_ptr().cast(), text.len() as c_int, copy) }
}

fn column(statement: *mut Prepared, index: c_int) -> Value {
    const INTEGER: c_int = 1;
    const FLOAT: c_int = 2;
    const TEXT: c_int = 3;
    const BLOB: c_int = 4;
    // SAFETY: the statement stands at a row that has this column.
    let kind = unsafe { sqlite3_column_type(statement, index) };
    let bytes = || {
        // SAFETY: as above; the bytes are valid until the next step, and copied before it.
        let (start, length) =
            unsafe { (sqlite3_column_blob(statement, index), sqlite3_column_bytes(statement, index)) };
        if start.is_null() {
            return Vec::new();
        }
        // SAFETY: SQLite says that so many bytes stand there.
        unsafe { std::slice::from_raw_parts(start.cast::<u8>(), length as usize) }.to_vec()
    };
    match kind {
        // SAFETY: as above.
        INTEGER => unsafe { sqlite3_column_int64(statement, index) }.into(),
        // SAFETY: as above.
        FLOAT => unsafe { sqlite3_column_double(statement, index) }.into(),
        TEXT => String::from_utf8_lossy(&bytes()).into_owned().into(),
        BLOB => Bytes(bytes()).into(),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_as_they_were_and_a_mistake_undoes_everything() {
        let database = Connection::open(":memory:").unwrap();
        let table = Sql::new("CREATE TABLE kept (a, b, c, d, e)");
        let row = Sql::new("INSERT INTO kept VALUES (?, ?, ?, ?, ?)").bind(1_i64 << 60).bind(0.5).bind("a\0ż");
        let row = row.bind(Bytes(vec![0, 255])).bind(Value::Null);
        let read = || Sql::new("SELECT * FROM kept");
        let rows = database.run(&[table, row, read()]).unwrap().pop().unwrap();
        let expected = (1_i64 << 60, 0.5, "a\0ż".to_string(), Bytes(vec![0, 255]), None::<i64>);
        assert_eq!(rows.read::<(i64, f64, String, Bytes, Option<i64>)>().unwrap(), [expected]);
        let error = database.run(&[Sql::new("DELETE FROM kept"), Sql::new("NONSENSE")]).unwrap_err();
        assert!(error.contains("NONSENSE"), "{error}");
        assert_eq!(database.run(&[read()]).unwrap()[0].0.len(), 1, "the deletion was undone");
    }
}
