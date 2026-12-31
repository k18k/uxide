// For: UxideDatabase UxideEncryptedDatabase
// A part of the native half of ../mod.rs: running statements.
import Foundation

/// SQLite, whichever library it comes from: the system's, or SQLCipher.
final class UxideSQLite {
    enum Value: Codable {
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

    struct Work: Decodable {
        struct Step: Decodable {
            let sql: String
            let values: [Value]
        }
        let file: String
        let steps: [Step]
    }

    struct Problem: Error {
        let message: String
        var code: Int32 = 0
    }

    typealias Destructor = @convention(c) (UnsafeMutableRawPointer?) -> Void

    /// The functions under their names in SQLite.
    struct Functions {
        let open_v2: @convention(c) (UnsafePointer<CChar>?, UnsafeMutablePointer<OpaquePointer?>?, Int32, UnsafePointer<CChar>?) -> Int32
        let close: @convention(c) (OpaquePointer?) -> Int32
        let errcode: @convention(c) (OpaquePointer?) -> Int32
        let errmsg: @convention(c) (OpaquePointer?) -> UnsafePointer<CChar>?
        let prepare_v2: @convention(c) (OpaquePointer?, UnsafePointer<CChar>?, Int32, UnsafeMutablePointer<OpaquePointer?>?, UnsafeMutablePointer<UnsafePointer<CChar>?>?) -> Int32
        let step: @convention(c) (OpaquePointer?) -> Int32
        let finalize: @convention(c) (OpaquePointer?) -> Int32
        let bind_parameter_count: @convention(c) (OpaquePointer?) -> Int32
        let bind_null: @convention(c) (OpaquePointer?, Int32) -> Int32
        let bind_int64: @convention(c) (OpaquePointer?, Int32, Int64) -> Int32
        let bind_double: @convention(c) (OpaquePointer?, Int32, Double) -> Int32
        let bind_text: @convention(c) (OpaquePointer?, Int32, UnsafePointer<CChar>?, Int32, Destructor?) -> Int32
        let bind_blob: @convention(c) (OpaquePointer?, Int32, UnsafeRawPointer?, Int32, Destructor?) -> Int32
        let bind_zeroblob: @convention(c) (OpaquePointer?, Int32, Int32) -> Int32
        let column_count: @convention(c) (OpaquePointer?) -> Int32
        let column_type: @convention(c) (OpaquePointer?, Int32) -> Int32
        let column_int64: @convention(c) (OpaquePointer?, Int32) -> Int64
        let column_double: @convention(c) (OpaquePointer?, Int32) -> Double
        let column_text: @convention(c) (OpaquePointer?, Int32) -> UnsafePointer<UInt8>?
        let column_blob: @convention(c) (OpaquePointer?, Int32) -> UnsafeRawPointer?
        let column_bytes: @convention(c) (OpaquePointer?, Int32) -> Int32
    }

    /// Numbers of SQLite's that never change.
    static let (ok, row, done, notADatabase): (Int32, Int32, Int32, Int32) = (0, 100, 101, 26)

    private let sqlite: Functions

    init(_ functions: Functions) { sqlite = functions }

    // MARK: Files

    /// Application Support, where the databases are.
    static func folder() throws -> URL {
        #if targetEnvironment(macCatalyst)
        // As `folder` in ios.rs: a test finds nothing of the one before it.
        let process = ProcessInfo.processInfo
        if process.environment["UXIDE_TEST_NAME"] != nil {
            let own = FileManager.default.temporaryDirectory.appendingPathComponent("uxidetest-\(process.processIdentifier)/Library/Application Support")
            try FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
            return own
        }
        #endif
        if let shared = UxideShared.folder {
            try FileManager.default.createDirectory(at: shared, withIntermediateDirectories: true)
            return shared
        }
        return try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    }

    static func check(_ file: String) throws {
        guard !file.isEmpty, !file.contains("/") else { throw Problem(message: "`\(file)` is not a file name") }
    }

    private static let lock = NSLock()
    private static var plain: Set<String> = []

    /// `Database` says which files it has open: they cannot be moved then.
    static func opened(_ file: String) { lock.withLock { _ = plain.insert(file) } }
    static func isOpen(_ file: String) -> Bool { lock.withLock { plain.contains(file) } }

    /// Opens a file, or creates it.
    func open(_ path: String) throws -> OpaquePointer {
        var database: OpaquePointer?
        // To read and write, and create what is not there.
        guard sqlite.open_v2(path, &database, 0x2 | 0x4, nil) == Self.ok, let database else {
            let problem = problem(database)
            close(database)
            throw problem
        }
        return database
    }

    func close(_ database: OpaquePointer?) { _ = sqlite.close(database) }

    // MARK: Statements

    /// Runs the statements in one transaction.
    func run(_ steps: [Work.Step], on database: OpaquePointer) throws -> [[[Value]]] {
        _ = try run("BEGIN IMMEDIATE", on: database)
        do {
            let answers = try steps.map { try run($0.sql, $0.values, on: database) }
            _ = try run("COMMIT", on: database)
            return answers
        } catch {
            _ = try? run("ROLLBACK", on: database)
            throw error
        }
    }

    func problem(_ database: OpaquePointer?) -> Problem {
        let message = sqlite.errmsg(database).map { String(cString: $0) } ?? "the database could not be opened"
        return Problem(message: message, code: sqlite.errcode(database) & 0xff)
    }

    func run(_ sql: String, _ values: [Value] = [], on database: OpaquePointer) throws -> [[Value]] {
        var statement: OpaquePointer?
        guard sqlite.prepare_v2(database, sql, -1, &statement, nil) == Self.ok else { throw problem(database) }
        defer { _ = sqlite.finalize(statement) }
        let places = sqlite.bind_parameter_count(statement)
        guard places == values.count else {
            throw Problem(message: "\(values.count) values for the \(places) places in: \(sql)")
        }
        // Tells SQLite to copy a text before it is gone.
        let copy = unsafeBitCast(-1, to: Destructor.self)
        for (index, value) in values.enumerated() {
            let place = Int32(index + 1)
            switch value {
            case .null: _ = sqlite.bind_null(statement, place)
            case .integer(let integer): _ = sqlite.bind_int64(statement, place, integer)
            case .real(let real): _ = sqlite.bind_double(statement, place, real)
            case .text(let text): _ = sqlite.bind_text(statement, place, text, -1, copy)
            // Nothing at all would be NULL.
            case .bytes(let bytes) where bytes.isEmpty: _ = sqlite.bind_zeroblob(statement, place, 0)
            case .bytes(let bytes):
                _ = bytes.withUnsafeBytes { sqlite.bind_blob(statement, place, $0.baseAddress, Int32($0.count), copy) }
            }
        }
        var rows: [[Value]] = []
        while true {
            switch sqlite.step(statement) {
            case Self.done: return rows
            case Self.row: rows.append((0..<sqlite.column_count(statement)).map { column(statement, $0) })
            default: throw problem(database)
            }
        }
    }

    private func blob(_ statement: OpaquePointer?, _ index: Int32) -> Data {
        guard let start = sqlite.column_blob(statement, index) else { return Data() }
        return Data(bytes: start, count: Int(sqlite.column_bytes(statement, index)))
    }

    private func column(_ statement: OpaquePointer?, _ index: Int32) -> Value {
        switch sqlite.column_type(statement, index) {
        case 5: .null
        case 1: .integer(sqlite.column_int64(statement, index))
        case 2: .real(sqlite.column_double(statement, index))
        case 4: .bytes(blob(statement, index))
        default: .text(sqlite.column_text(statement, index).map { String(cString: $0) } ?? "")
        }
    }
}

extension UxideCall {
    /// Answers with what `work` returns, or says what went wrong.
    func answer<T: Encodable>(_ work: () throws -> T) {
        do {
            reply(try work())
        } catch let problem as UxideSQLite.Problem {
            fail(problem.message)
        } catch {
            fail(error.localizedDescription)
        }
    }
}
