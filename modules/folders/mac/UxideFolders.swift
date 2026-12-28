// For: UxideFolders
import CoreServices
import UIKit
import UniformTypeIdentifiers

/// A folder that the user has chosen. The sandbox lets the app into it only with a bookmark, which
/// is kept beside the app's storage under the address of the folder.
@objc(UxideFolders)
final class UxideFolders: NSObject, UIDocumentPickerDelegate {
    private struct Failure: LocalizedError { let errorDescription: String? }

    private static let key = "uxide.folders"
    private static let queue = DispatchQueue(label: "uxide.folders", qos: .userInitiated)
    private var picking: UxideCall?

    @objc func pick(_ call: UxideCall) {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        picker.delegate = self
        picking?.reply(String?.none)
        picking = call
        call.show(picker)
    }

    func documentPicker(_: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        defer { picking = nil }
        guard let url = urls.first else { return picking?.reply(String?.none) ?? () }
        let isOpen = url.startAccessingSecurityScopedResource()
        defer { if isOpen { url.stopAccessingSecurityScopedResource() } }
        do {
            let mark = try url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil)
            var all = UserDefaults.standard.dictionary(forKey: Self.key) ?? [:]
            all[url.absoluteString] = mark
            UserDefaults.standard.set(all, forKey: Self.key)
            picking?.reply(String?.some(url.absoluteString))
        } catch {
            picking?.fail(error.localizedDescription)
        }
    }

    func documentPickerWasCancelled(_: UIDocumentPickerViewController) {
        picking?.reply(String?.none)
        picking = nil
    }

    /// Runs `work` with the folder, where the interface does not wait for it.
    private func inside<T: Encodable>(_ call: UxideCall, _ work: @escaping (URL) throws -> T) {
        let address = call.string("folder")
        Self.queue.async {
            do {
                let folder = try Self.open(address)
                defer { folder.stopAccessingSecurityScopedResource() }
                call.reply(try work(folder))
            } catch {
                call.fail(error.localizedDescription)
            }
        }
    }

    private static func open(_ address: String) throws -> URL {
        guard var url = URL(string: address), url.isFileURL else {
            throw Failure(errorDescription: "`\(address)` is not a folder")
        }
        if let mark = UserDefaults.standard.dictionary(forKey: key)?[address] as? Data {
            var isOld = false
            // Leads to the folder also after it was moved or renamed.
            url = try URL(resolvingBookmarkData: mark, options: .withSecurityScope, relativeTo: nil, bookmarkDataIsStale: &isOld)
        }
        _ = url.startAccessingSecurityScopedResource()
        return url
    }

    /// The file with this name, which must not lead out of the folder.
    private static func file(_ folder: URL, _ name: String) throws -> URL {
        if name.isEmpty || name == "." || name == ".." || name.contains("/") || name.contains("\0") {
            throw Failure(errorDescription: "`\(name)` is not a file name")
        }
        return folder.appendingPathComponent(name, isDirectory: false)
    }

    private struct Wanted: Decodable { let ends: [String] }
    private struct Contents: Decodable { let contents: String }

    /// A name, the size and the time of the last change.
    private struct Found: Encodable {
        let name: String
        let size: Int
        let changed: Double

        func encode(to encoder: Encoder) throws {
            var all = encoder.unkeyedContainer()
            try all.encode(name)
            try all.encode(size)
            try all.encode(changed)
        }
    }

    @objc func files(_ call: UxideCall) {
        let ends = (try? call.decode(Wanted.self).ends) ?? []
        inside(call) { folder in
            let keys: Set<URLResourceKey> = [.isRegularFileKey, .fileSizeKey, .contentModificationDateKey]
            let all = try FileManager.default.contentsOfDirectory(
                at: folder, includingPropertiesForKeys: Array(keys), options: .skipsHiddenFiles)
            return try all.compactMap { file -> Found? in
                let name = file.lastPathComponent
                guard ends.isEmpty || ends.contains(where: name.hasSuffix) else { return nil }
                let about = try file.resourceValues(forKeys: keys)
                guard about.isRegularFile == true else { return nil }
                let changed = about.contentModificationDate?.timeIntervalSince1970 ?? 0
                return Found(name: name, size: about.fileSize ?? 0, changed: changed * 1000)
            }
        }
    }

    @objc func read(_ call: UxideCall) {
        let name = call.string("name")
        inside(call) { try Data(contentsOf: Self.file($0, name)).base64EncodedString() }
    }

    @objc func write(_ call: UxideCall) {
        let (name, contents) = (call.string("name"), call.string("contents"))
        inside(call) { folder -> Bool? in
            guard let data = Data(base64Encoded: contents) else { throw Failure(errorDescription: "the contents are damaged") }
            // Into another file first, which then gets the name.
            try data.write(to: Self.file(folder, name), options: .atomic)
            return nil
        }
    }

    @objc func rename(_ call: UxideCall) {
        let (name, new) = (call.string("name"), call.string("new_name"))
        inside(call) { folder -> Bool? in
            let (from, to) = (try Self.file(folder, name), try Self.file(folder, new))
            // Only another case of the letters is the same file for most disks.
            if name.lowercased() == new.lowercased() {
                guard Darwin.rename(from.path, to.path) == 0 else { throw Failure(errorDescription: String(cString: strerror(errno))) }
            } else {
                try FileManager.default.moveItem(at: from, to: to)
            }
            return nil
        }
    }

    @objc func remove(_ call: UxideCall) {
        let name = call.string("name")
        inside(call) { folder -> Bool? in
            try FileManager.default.trashItem(at: Self.file(folder, name), resultingItemURL: nil)
            return nil
        }
    }

    @objc func changes(_ call: UxideCall) {
        guard let folder = try? Self.open(call.string("folder")) else { return }
        let watch = Watch(folder) { call.reply() }
        call.onCancel { watch.stop() }
    }

    /// Hears of changes in a folder, also of those inside of its files.
    private final class Watch {
        private let folder: URL
        private let changed: () -> Void
        private var stream: FSEventStreamRef?

        init(_ folder: URL, _ changed: @escaping () -> Void) {
            (self.folder, self.changed) = (folder, changed)
            // Several changes at once are told once.
            let pause = 0.15
            var context = FSEventStreamContext()
            context.info = Unmanaged.passUnretained(self).toOpaque()
            stream = FSEventStreamCreate(
                nil, { _, info, _, _, _, _ in Unmanaged<Watch>.fromOpaque(info!).takeUnretainedValue().changed() },
                &context, [folder.path] as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), pause,
                FSEventStreamCreateFlags(kFSEventStreamCreateFlagNone))
            guard let stream else { return }
            FSEventStreamSetDispatchQueue(stream, .main)
            FSEventStreamStart(stream)
        }

        func stop() {
            if let stream {
                FSEventStreamStop(stream)
                FSEventStreamInvalidate(stream)
                FSEventStreamRelease(stream)
            }
            stream = nil
            folder.stopAccessingSecurityScopedResource()
        }
    }
}
