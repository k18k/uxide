// For: UxidePhotos UxideCamera
// The native half of crates/uxide/src/device.rs.
import PhotosUI
import UIKit
import UniformTypeIdentifiers

/// Photos the user picks, copied to a place the app may read. This needs no
/// permission: the app sees only what was picked.
@objc(UxidePhotos)
final class UxidePhotos: UxidePicking, PHPickerViewControllerDelegate {
    @objc func pickPhoto(_ call: UxideCall) {
        var options = PHPickerConfiguration()
        options.filter = .images
        let picker = PHPickerViewController(configuration: options)
        picker.delegate = self
        present(picker, for: call)
    }

    func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
        picker.dismiss(animated: true)
        guard let provider = results.first?.itemProvider else { return finish(nil) }
        let name = provider.suggestedName ?? "photo"
        provider.loadDataRepresentation(forTypeIdentifier: UTType.image.identifier) { data, error in
            guard let data, let image = UIImage(data: data) else {
                let message = error?.localizedDescription ?? "the photo could not be read"
                return DispatchQueue.main.async { self.fail(message) }
            }
            self.save(image, name: name)
        }
    }
}
