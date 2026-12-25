// For: UxideFiles
// The native half of crates/uxide/src/device.rs.
import UIKit
import UniformTypeIdentifiers

/// Files the user picks, copied to a place the app may read.
@objc(UxideFiles)
final class UxideFiles: UxidePicking, UIDocumentPickerDelegate {
    @objc func pickFile(_ call: UxideCall) {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.delegate = self
        present(picker, for: call)
    }

    func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let url = urls.first else { return finish(nil) }
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        finish(Picked(url: url.absoluteString, name: url.lastPathComponent, mime: mime, size: size))
    }

    func documentPickerWasCancelled(_ picker: UIDocumentPickerViewController) { finish(nil) }
}
