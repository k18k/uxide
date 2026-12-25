// For: UxideExports
// The native half of crates/uxide/src/device.rs.
import UIKit

/// Files the app hands out.
@objc(UxideExports)
final class UxideExports: NSObject, UIDocumentPickerDelegate {
    private var call: UxideCall?

    /// Writes the file into a folder of its own, so that it keeps its name.
    private func write(_ call: UxideCall) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let file = folder.appendingPathComponent(call.string("name"))
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try (Data(base64Encoded: call.string("data")) ?? Data()).write(to: file)
            return file
        } catch {
            call.fail(error.localizedDescription)
            return nil
        }
    }

    /// A copy under the name it should have. It takes no space of its own on iOS.
    private func copy(_ call: UxideCall) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let file = folder.appendingPathComponent(call.string("name"))
        do {
            guard let source = URL(string: call.string("url")), source.isFileURL else { throw CocoaError(.fileNoSuchFile) }
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: source, to: file)
            return file
        } catch {
            call.fail(error.localizedDescription)
            return nil
        }
    }

    @objc func share(_ call: UxideCall) { if let file = write(call) { share(file, call) } }
    @objc func shareFile(_ call: UxideCall) { if let file = copy(call) { share(file, call) } }
    @objc func save(_ call: UxideCall) { if let file = write(call) { save(file, call) } }
    @objc func saveFile(_ call: UxideCall) { if let file = copy(call) { save(file, call) } }

    private func share(_ file: URL, _ call: UxideCall) {
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        // An iPad shows it as a bubble, which has to point somewhere.
        if let popover = sheet.popoverPresentationController, let view = call.controller?.view {
            popover.sourceView = view
            popover.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 0, height: 0)
            popover.permittedArrowDirections = []
        }
        call.show(sheet)
        call.reply()
    }

    private func save(_ file: URL, _ call: UxideCall) {
        self.call?.reply(false)
        self.call = call
        let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: true)
        picker.delegate = self
        call.show(picker)
    }

    private func finish(_ saved: Bool) {
        call?.reply(saved)
        call = nil
    }

    func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { finish(true) }
    func documentPickerWasCancelled(_ picker: UIDocumentPickerViewController) { finish(false) }
}
