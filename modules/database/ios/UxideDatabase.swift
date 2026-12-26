// For: UxideDatabase
// The native half of ../mod.rs.
import Foundation
import SQLite3

/// SQLite databases in the app's own folder.
@objc(UxideDatabase)
final class UxideDatabase: NSObject {
    /// One statement after another, away from the main thread.
    private let queue = DispatchQueue(label: "uxide.database")
    private var open: [String: OpaquePointer] = [:]

    private let sqlite = UxideSQLite(UxideSQLite.Functions(
        open_v2: sqlite3_open_v2, close: sqlite3_close, errcode: sqlite3_errcode, errmsg: sqlite3_errmsg,
        prepare_v2: sqlite3_prepare_v2, step: sqlite3_step, finalize: sqlite3_finalize,
        bind_parameter_count: sqlite3_bind_parameter_count, bind_null: sqlite3_bind_null,
        bind_int64: sqlite3_bind_int64, bind_double: sqlite3_bind_double, bind_text: sqlite3_bind_text,
        bind_blob: sqlite3_bind_blob, bind_zeroblob: sqlite3_bind_zeroblob, column_count: sqlite3_column_count,
        column_type: sqlite3_column_type, column_int64: sqlite3_column_int64, column_double: sqlite3_column_double,
        column_text: sqlite3_column_text, column_blob: sqlite3_column_blob, column_bytes: sqlite3_column_bytes
    ))

    @objc func run(_ call: UxideCall) {
        queue.async {
            call.answer {
                let work = try call.decode(UxideSQLite.Work.self)
                return try self.sqlite.run(work.steps, on: self.database(work.file))
            }
        }
    }

    private func database(_ file: String) throws -> OpaquePointer {
        if let database = open[file] { return database }
        try UxideSQLite.check(file)
        UxideSQLite.opened(file)
        let database = try sqlite.open(UxideSQLite.folder().appendingPathComponent(file).path)
        open[file] = database
        return database
    }
}
