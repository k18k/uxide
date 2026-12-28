// For: UxideFolders
#if targetEnvironment(macCatalyst)
import CoreServices
#endif
import UIKit
import UniformTypeIdentifiers

/// A folder that the user has chosen. The system lets the app into it only with a bookmark, which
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
            try Self.keep(url, as: url.absoluteString)
            picking?.reply(String?.some(url.absoluteString))
        } catch {
            picking?.fail(error.localizedDescription)
        }
    }

    #if targetEnvironment(macCatalyst)
    private static let making: URL.BookmarkCreationOptions = .withSecurityScope
    private static let resolving: URL.BookmarkResolutionOptions = .withSecurityScope
    #else
    // On a phone every bookmark from the picker carries the right to the folder.
    private static let making: URL.BookmarkCreationOptions = []
    private static let resolving: URL.BookmarkResolutionOptions = []
    #endif

    /// Writes down the right to a folder, for the next start of the app.
    private static func keep(_ url: URL, as address: String) throws {
        let mark = try url.bookmarkData(options: making, includingResourceValuesForKeys: nil, relativeTo: nil)
        var all = UserDefaults.standard.dictionary(forKey: key) ?? [:]
        all[address] = mark
        UserDefaults.standard.set(all, forKey: key)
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
        var isOld = false
        if let mark = UserDefaults.standard.dictionary(forKey: key)?[address] as? Data {
            // Leads to the folder also after it was moved or renamed.
            url = try URL(resolvingBookmarkData: mark, options: resolving, relativeTo: nil, bookmarkDataIsStale: &isOld)
        }
        _ = url.startAccessingSecurityScopedResource()
        // It works once more, and then the system wants a new one.
        if isOld { try? keep(url, as: address) }
        return url
    }

    /// Works with a file while no other program does. iCloud downloads a file for this.
    private static func coordinated<T>(_ file: URL, writes: Bool, _ work: (URL) throws -> T) throws -> T {
        var problem: NSError?
        var answer: Result<T, Error>?
        let run = { (url: URL) in answer = Result { try work(url) } }
        if writes {
            NSFileCoordinator().coordinate(writingItemAt: file, options: .forReplacing, error: &problem, byAccessor: run)
        } else {
            NSFileCoordinator().coordinate(readingItemAt: file, options: [], error: &problem, byAccessor: run)
        }
        if let problem { throw problem }
        guard let answer else { throw CocoaError(.fileNoSuchFile) }
        return try answer.get()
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
        inside(call) { folder in
            try Self.coordinated(Self.file(folder, name), writes: false) { try Data(contentsOf: $0).base64EncodedString() }
        }
    }

    @objc func write(_ call: UxideCall) {
        let (name, contents) = (call.string("name"), call.string("contents"))
        inside(call) { folder -> Bool? in
            guard let data = Data(base64Encoded: contents) else { throw Failure(errorDescription: "the contents are damaged") }
            // Into another file first, which then gets the name.
            try Self.coordinated(Self.file(folder, name), writes: true) { try data.write(to: $0, options: .atomic) }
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
            let file = try Self.file(folder, name)
            do {
                try FileManager.default.trashItem(at: file, resultingItemURL: nil)
            } catch CocoaError.featureUnsupported {
                // Not every place on a phone has a trash.
                try FileManager.default.removeItem(at: file)
            }
            return nil
        }
    }

    @objc func changes(_ call: UxideCall) {
        guard let folder = try? Self.open(call.string("folder")) else { return }
        let watch = Watch(folder) { call.reply() }
        call.onCancel { watch.stop() }
    }

    #if targetEnvironment(macCatalyst)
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
    #else
    /// Hears of files that come, go or are replaced, and of what programs like iCloud say about
    /// changes inside of them.
    private final class Watch: NSObject, NSFilePresenter {
        let presentedItemURL: URL?
        let presentedItemOperationQueue = OperationQueue.main
        private let folder: URL
        private let changed: () -> Void
        private var source: DispatchSourceFileSystemObject?
        private var isWaiting = false
        private var isOver = false

        init(_ folder: URL, _ changed: @escaping () -> Void) {
            self.folder = folder
            self.changed = changed
            presentedItemURL = folder
            super.init()
            NSFileCoordinator.addFilePresenter(self)
            let place = Darwin.open(folder.path, O_EVTONLY)
            guard place >= 0 else { return }
            let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: place, eventMask: [.write, .rename, .delete], queue: .main)
            source.setEventHandler { [weak self] in self?.tell() }
            source.setCancelHandler { close(place) }
            source.resume()
            self.source = source
        }

        func presentedSubitemDidChange(at _: URL) { tell() }
        func presentedItemDidChange() { tell() }

        /// Several changes at once are told once.
        private func tell() {
            guard !isWaiting else { return }
            isWaiting = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in
                guard let self, !self.isOver else { return }
                self.isWaiting = false
                self.changed()
            }
        }

        func stop() {
            isOver = true
            NSFileCoordinator.removeFilePresenter(self)
            source?.cancel()
            source = nil
            folder.stopAccessingSecurityScopedResource()
        }
    }
    #endif
}
