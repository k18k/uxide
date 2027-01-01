//! SQLite of a computer: for apps for Linux and Windows, and for tests with `Headless`.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;

use uxv::Json;

use super::{Rows, Sql};
use crate::bytes::Bytes;
use crate::library::library;

#[repr(C)]
pub(crate) struct Sqlite {
    _opaque: [u8; 0],
}

#[repr(C)]
pub(crate) struct Prepared {
    _opaque: [u8; 0],
}

const ROW: c_int = 100;
const DONE: c_int = 101;

#[cfg(target_os = "macos")]
const FILE: &str = "/usr/lib/libsqlite3.dylib";
// Windows has it for its own programs and for others.
#[cfg(target_os = "windows")]
const FILE: &str = "winsqlite3.dll";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FILE: &str = "libsqlite3.so.0";

// Looked for when somebody opens a database, so that a server or a test that has none needs nothing.
library!(Functions, FILE, {
    fn sqlite3_open_v2(*const c_char, *mut *mut Sqlite, c_int, *const c_char) -> c_int;
    fn sqlite3_close_v2(*mut Sqlite) -> c_int;
    fn sqlite3_errmsg(*mut Sqlite) -> *const c_char;
    fn sqlite3_busy_timeout(*mut Sqlite, c_int) -> c_int;
    fn sqlite3_get_autocommit(*mut Sqlite) -> c_int;
    fn sqlite3_prepare_v2(*mut Sqlite, *const c_char, c_int, *mut *mut Prepared, *mut *const c_char) -> c_int;
    fn sqlite3_step(*mut Prepared) -> c_int;
    fn sqlite3_finalize(*mut Prepared) -> c_int;
    fn sqlite3_bind_null(*mut Prepared, c_int) -> c_int;
    fn sqlite3_bind_int64(*mut Prepared, c_int, i64) -> c_int;
    fn sqlite3_bind_double(*mut Prepared, c_int, f64) -> c_int;
    fn sqlite3_bind_text(*mut Prepared, c_int, *const c_char, c_int, *const c_void) -> c_int;
    fn sqlite3_bind_blob(*mut Prepared, c_int, *const c_void, c_int, *const c_void) -> c_int;
    fn sqlite3_bind_zeroblob(*mut Prepared, c_int, c_int) -> c_int;
    fn sqlite3_column_count(*mut Prepared) -> c_int;
    fn sqlite3_column_type(*mut Prepared, c_int) -> c_int;
    fn sqlite3_column_int64(*mut Prepared, c_int) -> i64;
    fn sqlite3_column_double(*mut Prepared, c_int) -> f64;
    fn sqlite3_column_blob(*mut Prepared, c_int) -> *const c_void;
    fn sqlite3_column_bytes(*mut Prepared, c_int) -> c_int;
});

pub(crate) struct Connection {
    database: *mut Sqlite,
    sqlite: &'static Functions,
}

// SAFETY: it is opened for use by several threads one at a time, and stands behind a lock.
unsafe impl Send for Connection {}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: `open` has opened it, and nobody uses it any more.
        unsafe { (self.sqlite.sqlite3_close_v2)(self.database) };
    }
}

impl Connection {
    /// `:memory:` is a database without a file.
    pub(crate) fn open(path: &str) -> Result<Connection, String> {
        const READ_WRITE: c_int = 2;
        const CREATE: c_int = 4;
        const ONE_AT_A_TIME: c_int = 0x8000;
        let sqlite = Functions::get()?;
        let (path, mut database) = (CString::new(path).map_err(|error| error.to_string())?, null_mut());
        // SAFETY: the path is a C string, and `database` takes the pointer.
        let status = unsafe {
            (sqlite.sqlite3_open_v2)(
                path.as_ptr(),
                &mut database,
                READ_WRITE | CREATE | ONE_AT_A_TIME,
                std::ptr::null(),
            )
        };
        // Also after an error, which it can tell about and has to be closed for.
        let connection = Connection { database, sqlite };
        if status != 0 {
            return Err(connection.error());
        }
        // SAFETY: the connection is open. A second window of the app may be writing.
        unsafe { (sqlite.sqlite3_busy_timeout)(connection.database, 5000) };
        Ok(connection)
    }

    fn error(&self) -> String {
        if self.database.is_null() {
            return "there is not enough memory".to_string();
        }
        // SAFETY: SQLite returns a C string that is valid until its next call.
        unsafe { CStr::from_ptr((self.sqlite.sqlite3_errmsg)(self.database)) }.to_string_lossy().into_owned()
    }

    /// Runs the statements in one transaction, and returns the rows of each.
    pub(crate) fn run(&self, steps: &[Sql]) -> Result<Vec<Rows>, String> {
        self.step("BEGIN", &[])?;
        let answers: Result<Vec<_>, _> = steps.iter().map(|step| self.step(&step.text, &step.values)).collect();
        let answers = answers.and_then(|answers| self.step("COMMIT", &[]).map(|_| answers));
        // SAFETY: the connection is open. Some errors have ended the transaction already.
        if answers.is_err() && unsafe { (self.sqlite.sqlite3_get_autocommit)(self.database) } == 0 {
            let _ = self.step("ROLLBACK", &[]);
        }
        answers
    }

    fn step(&self, sql: &str, values: &[Json<'static>]) -> Result<Rows, String> {
        struct Statement(*mut Prepared, &'static Functions);
        impl Drop for Statement {
            fn drop(&mut self) {
                // SAFETY: SQLite has made it, and takes null as well.
                unsafe { (self.1.sqlite3_finalize)(self.0) };
            }
        }
        let sqlite = self.sqlite;
        let mut statement = Statement(null_mut(), sqlite);
        // SAFETY: the text is valid for the length given with it, and `statement` takes the pointer.
        let status = unsafe {
            (sqlite.sqlite3_prepare_v2)(
                self.database,
                sql.as_ptr().cast(),
                sql.len() as c_int,
                &mut statement.0,
                null_mut(),
            )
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
            match unsafe { (sqlite.sqlite3_step)(statement.0) } {
                ROW => {
                    // SAFETY: as above.
                    let count = unsafe { (sqlite.sqlite3_column_count)(statement.0) };
                    rows.push((0..count).map(|index| self.column(statement.0, index)).collect());
                }
                DONE => return Ok(Rows(rows)),
                _ => return Err(self.error()),
            }
        }
    }

    fn bind(&self, statement: *mut Prepared, index: c_int, value: &Json<'_>) -> c_int {
        /// Tells SQLite to make its own copy.
        const COPY: *const c_void = usize::MAX as *const c_void;
        let sqlite = self.sqlite;
        let bytes = matches!(value, Json::Object(_))
            .then(|| crate::data::told_value::<Bytes>(value.clone()).unwrap_or_default().0);
        // SAFETY: the statement is prepared, and the pointers are valid for the lengths given with
        // them during the call, in which SQLite copies them.
        unsafe {
            match (value, bytes) {
                (Json::Null, _) => (sqlite.sqlite3_bind_null)(statement, index),
                // A null pointer or a dangling one of an empty vector would store NULL.
                (_, Some(bytes)) if bytes.is_empty() => (sqlite.sqlite3_bind_zeroblob)(statement, index, 0),
                (_, Some(bytes)) => {
                    (sqlite.sqlite3_bind_blob)(statement, index, bytes.as_ptr().cast(), bytes.len() as c_int, COPY)
                }
                (Json::Number(_), _) => match value.as_number::<i64>() {
                    Some(number) => (sqlite.sqlite3_bind_int64)(statement, index, number),
                    None => {
                        (sqlite.sqlite3_bind_double)(statement, index, value.as_number::<f64>().unwrap_or_default())
                    }
                },
                (Json::Text(text), _) => self.bind_text(statement, index, text, COPY),
                (other, _) => self.bind_text(statement, index, &other.to_string(), COPY),
            }
        }
    }

    /// # Safety
    ///
    /// The statement must be prepared.
    unsafe fn bind_text(&self, statement: *mut Prepared, index: c_int, text: &str, copy: *const c_void) -> c_int {
        // SAFETY: the text is valid for the length given with it, and SQLite copies it.
        unsafe { (self.sqlite.sqlite3_bind_text)(statement, index, text.as_ptr().cast(), text.len() as c_int, copy) }
    }

    fn column(&self, statement: *mut Prepared, index: c_int) -> Json<'static> {
        let sqlite = self.sqlite;
        const INTEGER: c_int = 1;
        const FLOAT: c_int = 2;
        const TEXT: c_int = 3;
        const BLOB: c_int = 4;
        // SAFETY: the statement stands at a row that has this column.
        let kind = unsafe { (sqlite.sqlite3_column_type)(statement, index) };
        let bytes = || {
            // SAFETY: as above; the bytes are valid until the next step, and copied before it.
            let (start, length) = unsafe {
                ((sqlite.sqlite3_column_blob)(statement, index), (sqlite.sqlite3_column_bytes)(statement, index))
            };
            if start.is_null() {
                return Vec::new();
            }
            // SAFETY: SQLite says that so many bytes stand there.
            unsafe { std::slice::from_raw_parts(start.cast::<u8>(), length as usize) }.to_vec()
        };
        match kind {
            // SAFETY: as above.
            INTEGER => unsafe { (sqlite.sqlite3_column_int64)(statement, index) }.into(),
            // SAFETY: as above.
            FLOAT => unsafe { (sqlite.sqlite3_column_double)(statement, index) }.into(),
            TEXT => String::from_utf8_lossy(&bytes()).into_owned().into(),
            BLOB => Bytes(bytes()).into(),
            _ => Json::Null,
        }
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
        let row = row.bind(Bytes(vec![0, 255])).bind(Json::Null);
        let read = || Sql::new("SELECT * FROM kept");
        let rows = database.run(&[table, row, read()]).unwrap().pop().unwrap();
        let expected = (1_i64 << 60, 0.5, "a\0ż".to_string(), Bytes(vec![0, 255]), None::<i64>);
        assert_eq!(rows.read::<(i64, f64, String, Bytes, Option<i64>)>().unwrap(), [expected]);
        let error = database.run(&[Sql::new("DELETE FROM kept"), Sql::new("NONSENSE")]).unwrap_err();
        assert!(error.contains("NONSENSE"), "{error}");
        assert_eq!(database.run(&[read()]).unwrap()[0].0.len(), 1, "the deletion was undone");
    }
}
