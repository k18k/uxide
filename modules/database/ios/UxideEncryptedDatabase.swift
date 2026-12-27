// For: UxideEncryptedDatabase
// The native half of ../encrypted.rs.
import Foundation
import Security

/// Databases that SQLCipher encrypts, each with a key of its own. The key is
/// made here, is kept in the Keychain and never leaves this file.
@objc(UxideEncryptedDatabase)
final class UxideEncryptedDatabase: NSObject {
    private typealias Problem = UxideSQLite.Problem

    /// SQLCipher, looked up by hand: its functions have the names of the
    /// system's SQLite, and an app can be linked to only one of each name.
    private struct Cipher {
        let sqlite: UxideSQLite
        let key: @convention(c) (OpaquePointer?, UnsafeRawPointer?, Int32) -> Int32

        init() throws {
            let path = (Bundle.main.privateFrameworksPath ?? "") + "/SQLCipher.framework/SQLCipher"
            guard let library = dlopen(path, RTLD_NOW | RTLD_LOCAL) else {
                throw Problem(message: "SQLCipher is not in the app")
            }
            func find<T>(_ name: String) throws -> T {
                guard let function = dlsym(library, "sqlite3_" + name) else {
                    throw Problem(message: "SQLCipher has no `sqlite3_\(name)`")
                }
                return unsafeBitCast(function, to: T.self)
            }
            sqlite = UxideSQLite(UxideSQLite.Functions(
                open_v2: try find("open_v2"), close: try find("close"), errcode: try find("errcode"),
                errmsg: try find("errmsg"), prepare_v2: try find("prepare_v2"), step: try find("step"),
                finalize: try find("finalize"), bind_parameter_count: try find("bind_parameter_count"),
                bind_null: try find("bind_null"), bind_int64: try find("bind_int64"), bind_double: try find("bind_double"),
                bind_text: try find("bind_text"), bind_blob: try find("bind_blob"), bind_zeroblob: try find("bind_zeroblob"),
                column_count: try find("column_count"), column_type: try find("column_type"),
                column_int64: try find("column_int64"), column_double: try find("column_double"),
                column_text: try find("column_text"), column_blob: try find("column_blob"),
                column_bytes: try find("column_bytes")
            ))
            key = try find("key")
        }
    }

    /// One call after another, so that two of them at the first start do not
    /// make two keys.
    private let queue = DispatchQueue(label: "uxide.encrypted")
    private var open: [String: OpaquePointer] = [:]
    private var loaded: Cipher?
    private let files = FileManager.default

    @objc func run(_ call: UxideCall) {
        queue.async {
            call.answer {
                let work = try call.decode(UxideSQLite.Work.self)
                return try self.cipher().sqlite.run(work.steps, on: self.database(work.file))
            }
        }
    }

    @objc func isLost(_ call: UxideCall) {
        queue.async {
            call.answer {
                let file = call.string("file")
                return try self.files.fileExists(atPath: self.path(file)) && self.savedKey(file) == nil
            }
        }
    }

    @objc func delete(_ call: UxideCall) {
        queue.async {
            call.answer { () -> String? in
                let file = call.string("file")
                let path = try self.path(file)
                if let database = self.open.removeValue(forKey: file) { self.loaded?.sqlite.close(database) }
                try self.remove(path + ".new")
                try self.remove(path)
                try self.removeFile(path + ".from")
                // Last: without the file it opens nothing, and the file without it is lost.
                let status = SecItemDelete(self.query(file) as CFDictionary)
                guard status == errSecSuccess || status == errSecItemNotFound else { throw self.problem(status) }
                return nil
            }
        }
    }

    @objc func encryptFrom(_ call: UxideCall) {
        queue.async {
            call.answer { () -> String? in
                try self.encrypt(call.string("file"), from: call.string("plain"))
                return nil
            }
        }
    }

    // MARK: Files

    private func cipher() throws -> Cipher {
        if let loaded { return loaded }
        let cipher = try Cipher()
        loaded = cipher
        return cipher
    }

    /// A folder of its own, which stays out of backups with all that SQLite puts
    /// beside a file: on another phone nobody could read it, since the key stays here.
    private func path(_ file: String) throws -> String {
        try UxideSQLite.check(file)
        var folder = try UxideSQLite.folder().appendingPathComponent("uxide.encrypted", isDirectory: true)
        if !files.fileExists(atPath: folder.path) {
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        return folder.appendingPathComponent(file).path
    }

    private func removeFile(_ path: String) throws {
        if files.fileExists(atPath: path) { try files.removeItem(atPath: path) }
    }

    /// Removes a database with what SQLite has put beside it.
    private func remove(_ path: String) throws {
        for end in ["-wal", "-shm", "-journal", ""] { try removeFile(path + end) }
    }

    private func database(_ file: String) throws -> OpaquePointer {
        if let database = open[file] { return database }
        let path = try path(file)
        let database = try unlock(path, for: file, isNew: !files.fileExists(atPath: path))
        open[file] = database
        return database
    }

    /// Opens a file with the key of `file`, and makes the key for a new one only.
    private func unlock(_ path: String, for file: String, isNew: Bool) throws -> OpaquePointer {
        guard var key = try savedKey(file) ?? (isNew ? newKey(file) : nil) else {
            throw Problem(message: "the key of `\(file)` is not on this device any more, so the file cannot be read")
        }
        defer { key.resetBytes(in: 0..<key.count) }
        // Written like this, SQLCipher takes the key as it is, and not as a password.
        var raw = Array("x'".utf8)
        raw.reserveCapacity(67)
        let digits = Array("0123456789abcdef".utf8)
        for byte in key { raw.append(contentsOf: [digits[Int(byte >> 4)], digits[Int(byte & 15)]]) }
        raw.append(UInt8(ascii: "'"))
        defer { for index in raw.indices { raw[index] = 0 } }

        let cipher = try cipher()
        let database = try cipher.sqlite.open(path)
        do {
            guard cipher.key(database, raw, Int32(raw.count)) == UxideSQLite.ok else { throw cipher.sqlite.problem(database) }
            // The first look into the file shows whether the key is right.
            _ = try cipher.sqlite.run("SELECT count(*) FROM sqlite_master", on: database)
            return database
        } catch {
            cipher.sqlite.close(database)
            if let problem = error as? Problem, problem.code == UxideSQLite.notADatabase {
                throw Problem(message: "`\(file)` cannot be read with its key: it is damaged, or was made with another key")
            }
            throw error
        }
    }

    // MARK: A database that was not encrypted

    /// The new file gets its name only when it is complete, and the old one goes
    /// only after that. A note beside it says so, in case the app is closed in between.
    private func encrypt(_ file: String, from plain: String) throws {
        try UxideSQLite.check(plain)
        let path = try path(file)
        let source = try UxideSQLite.folder().appendingPathComponent(plain).path
        let note = path + ".from"
        if files.fileExists(atPath: path) {
            if (try? String(contentsOfFile: note, encoding: .utf8)) == plain {
                try remove(source)
                try removeFile(note)
            } else if files.fileExists(atPath: source) {
                throw Problem(message: "`\(file)` is there already, so `\(plain)` was not moved into it")
            }
            return
        }
        guard files.fileExists(atPath: source) else { return }
        guard !UxideSQLite.isOpen(plain) else {
            throw Problem(message: "`\(plain)` is open: encrypt it before the first call of `Database` for it")
        }
        let new = path + ".new"
        try remove(new)
        let database = try unlock(new, for: file, isNew: true)
        do {
            try copy(source, into: database)
        } catch {
            loaded?.sqlite.close(database)
            try? remove(new)
            throw error
        }
        loaded?.sqlite.close(database)
        try Data(plain.utf8).write(to: URL(fileURLWithPath: note), options: .atomic)
        try files.moveItem(atPath: new, toPath: path)
        try remove(source)
        try removeFile(note)
    }

    private func copy(_ source: String, into database: OpaquePointer) throws {
        let sqlite = try cipher().sqlite
        func number(_ sql: String) throws -> Int64 {
            guard case .integer(let number)? = try sqlite.run(sql, on: database).first?.first else { return -1 }
            return number
        }
        _ = try sqlite.run("ATTACH DATABASE ? AS plain KEY ''", [.text(source)], on: database)
        _ = try sqlite.run("SELECT sqlcipher_export('main', 'plain')", on: database)
        // These are not in a table, so they are not copied.
        for name in ["user_version", "application_id"] {
            _ = try sqlite.run("PRAGMA main.\(name) = \(number("PRAGMA plain.\(name)"))", on: database)
        }
        let count = "SELECT count(*) FROM %@.sqlite_master WHERE name NOT LIKE 'sqlite\\_%%' ESCAPE '\\'"
        let isWhole = try number(String(format: count, "main")) == number(String(format: count, "plain"))
        guard isWhole, case .text("ok")? = try sqlite.run("PRAGMA main.quick_check", on: database).first?.first else {
            throw Problem(message: "the copy is not complete, so the database stays as it was")
        }
        _ = try sqlite.run("DETACH DATABASE plain", on: database)
    }

    // MARK: Keys

    /// Not with those of `Secrets`, where Rust could read it.
    private func query(_ file: String) -> [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "uxide.encrypted." + (Bundle.main.bundleIdentifier ?? "app"),
            kSecAttrAccount: file,
        ]
    }

    private func problem(_ status: OSStatus) -> Problem {
        Problem(message: SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)")
    }

    /// The key, or nil if there is none. Not being able to look, as before the
    /// phone is unlocked for the first time, is an error and not the same.
    private func savedKey(_ file: String) throws -> Data? {
        var query = query(file)
        query[kSecReturnData] = true
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let key = found as? Data, key.count == 32 else { throw problem(status) }
        return key
    }

    private func newKey(_ file: String) throws -> Data {
        var key = Data(count: 32)
        let made = key.withUnsafeMutableBytes { SecRandomCopyBytes(kSecRandomDefault, $0.count, $0.baseAddress!) }
        guard made == errSecSuccess else { throw problem(made) }
        var query = query(file)
        query[kSecValueData] = key
        query[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        // In the Keychain before the file is there: a file without a key would be lost.
        let status = SecItemAdd(query as CFDictionary, nil)
        guard status == errSecSuccess else { throw problem(status) }
        return key
    }
}
