// For: UxideDatabase
// The native half of crates/uxide/src/database.rs.
import Foundation
import SQLite3

/// SQLite databases in the app's own folder.
@objc(UxideDatabase)
final class UxideDatabase: NSObject {
    private enum Value: Codable {
        case null, integer(Int64), real(Double), text(String), bytes(Data)

        /// The same as in crates/uxide/src/bytes.rs.
        private static let mark = "$bytes"

        init(from decoder: Decoder) throws {
            let value = try decoder.singleValueContainer()
            if value.decodeNil() {
                self = .null
            } else if let integer = try? value.decode(Int64.self) {
                self = .integer(integer)
            } else if let real = try? value.decode(Double.self) {
                self = .real(real)
            } else if let text = try? value.decode(String.self) {
                self = .text(text)
            } else {
                let base64 = try value.decode([String: String].self)[Self.mark] ?? ""
                self = .bytes(Data(base64Encoded: base64) ?? Data())
            }
        }

        func encode(to encoder: Encoder) throws {
            var value = encoder.singleValueContainer()
            switch self {
            case .null: try value.encodeNil()
            case .integer(let integer): try value.encode(integer)
            case .real(let real): try value.encode(real)
            case .text(let text): try value.encode(text)
            case .bytes(let bytes): try value.encode([Self.mark: bytes.base64EncodedString()])
            }
        }
    }

    private struct Work: Decodable {
        struct Step: Decodable {
            let sql: String
            let values: [Value]
        }
        let file: String
        let steps: [Step]
    }

    private struct Problem: Error { let message: String }

    /// One statement after another, away from the main thread.
    private let queue = DispatchQueue(label: "uxide.database")
    private var open: [String: OpaquePointer] = [:]

    @objc func run(_ call: UxideCall) {
        queue.async {
            do {
                call.reply(try self.run(call.decode(Work.self)))
            } catch let problem as Problem {
                call.fail(problem.message)
            } catch {
                call.fail(error.localizedDescription)
            }
        }
    }

    private func run(_ work: Work) throws -> [[[Value]]] {
        let database = try database(work.file)
        _ = try run("BEGIN IMMEDIATE", [], on: database)
        do {
            let answers = try work.steps.map { try run($0.sql, $0.values, on: database) }
            _ = try run("COMMIT", [], on: database)
            return answers
        } catch {
            _ = try? run("ROLLBACK", [], on: database)
            throw error
        }
    }

    private func database(_ file: String) throws -> OpaquePointer {
        if let database = open[file] { return database }
        guard !file.isEmpty, !file.contains("/") else { throw Problem(message: "`\(file)` is not a file name") }
        let folder = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )
        var database: OpaquePointer?
        guard sqlite3_open(folder.appendingPathComponent(file).path, &database) == SQLITE_OK, let database else {
            let problem = problem(database)
            sqlite3_close(database)
            throw problem
        }
        open[file] = database
        return database
    }

    private func problem(_ database: OpaquePointer?) -> Problem {
        Problem(message: sqlite3_errmsg(database).map { String(cString: $0) } ?? "the database could not be opened")
    }

    private func run(_ sql: String, _ values: [Value], on database: OpaquePointer) throws -> [[Value]] {
        var statement: OpaquePointer?
        guard sqlite3_prepare_v2(database, sql, -1, &statement, nil) == SQLITE_OK else { throw problem(database) }
        defer { sqlite3_finalize(statement) }
        guard sqlite3_bind_parameter_count(statement) == values.count else {
            throw Problem(message: "\(values.count) values for the \(sqlite3_bind_parameter_count(statement)) places in: \(sql)")
        }
        // Tells SQLite to copy a text before it is gone.
        let copy = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        for (index, value) in values.enumerated() {
            let place = Int32(index + 1)
            switch value {
            case .null: sqlite3_bind_null(statement, place)
            case .integer(let integer): sqlite3_bind_int64(statement, place, integer)
            case .real(let real): sqlite3_bind_double(statement, place, real)
            case .text(let text): sqlite3_bind_text(statement, place, text, -1, copy)
            // Nothing at all would be NULL.
            case .bytes(let bytes) where bytes.isEmpty: sqlite3_bind_zeroblob(statement, place, 0)
            case .bytes(let bytes):
                _ = bytes.withUnsafeBytes { sqlite3_bind_blob(statement, place, $0.baseAddress, Int32($0.count), copy) }
            }
        }
        var rows: [[Value]] = []
        while true {
            switch sqlite3_step(statement) {
            case SQLITE_DONE: return rows
            case SQLITE_ROW: rows.append((0..<sqlite3_column_count(statement)).map { column(statement, $0) })
            default: throw problem(database)
            }
        }
    }

    private func blob(_ statement: OpaquePointer?, _ index: Int32) -> Data {
        guard let start = sqlite3_column_blob(statement, index) else { return Data() }
        return Data(bytes: start, count: Int(sqlite3_column_bytes(statement, index)))
    }

    private func column(_ statement: OpaquePointer?, _ index: Int32) -> Value {
        switch sqlite3_column_type(statement, index) {
        case SQLITE_NULL: .null
        case SQLITE_INTEGER: .integer(sqlite3_column_int64(statement, index))
        case SQLITE_FLOAT: .real(sqlite3_column_double(statement, index))
        case SQLITE_BLOB: .bytes(blob(statement, index))
        default: .text(sqlite3_column_text(statement, index).map { String(cString: $0) } ?? "")
        }
    }
}
