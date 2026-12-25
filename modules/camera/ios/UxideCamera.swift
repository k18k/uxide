// For: UxideCamera
// The native half of crates/uxide/src/device.rs.
import UIKit

/// Photos the user takes.
@objc(UxideCamera)
final class UxideCamera: UxidePicking, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
    /// For a device without a camera, such as the simulator.
    private lazy var photos = UxidePhotos()

    @objc func takePhoto(_ call: UxideCall) {
        guard UIImagePickerController.isSourceTypeAvailable(.camera) else { return photos.pickPhoto(call) }
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            return call.fail("add NSCameraUsageDescription under [ios.info] in uxide.toml")
        }
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = self
        present(picker, for: call)
    }

    func imagePickerController(
        _ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
    ) {
        picker.dismiss(animated: true)
        guard let image = info[.originalImage] as? UIImage else { return finish(nil) }
        DispatchQueue.global(qos: .userInitiated).async { self.save(image, name: "photo") }
    }

    func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
        picker.dismiss(animated: true)
        finish(nil)
    }
}
