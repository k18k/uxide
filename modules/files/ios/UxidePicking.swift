// For: UxidePhotos UxideCamera UxideFiles
// The native half of crates/uxide/src/device.rs.
import UIKit

/// What the modules for photos, the camera and files share: one open screen
/// of the system, and a copy of what was picked.
class UxidePicking: NSObject, UIAdaptivePresentationControllerDelegate {
    struct Picked: Encodable {
        let url: String
        let name: String
        let mime: String
        let size: Int
    }

    private var call: UxideCall?

    func present(_ picker: UIViewController, for call: UxideCall) {
        self.call?.reply(Picked?.none)
        self.call = call
        picker.presentationController?.delegate = self
        call.show(picker)
    }

    func finish(_ picked: Picked?) {
        call?.reply(picked)
        call = nil
    }

    func fail(_ message: String) {
        call?.fail(message)
        call = nil
    }

    /// Swiped away.
    func presentationControllerDidDismiss(_ controller: UIPresentationController) { finish(nil) }

    /// Writes the photo as an upright JPEG that is not larger than needed.
    func save(_ image: UIImage, name: String) {
        let pixels = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        let shrink = min(1, 2560 / max(pixels.width, pixels.height))
        let size = CGSize(width: (pixels.width * shrink).rounded(), height: (pixels.height * shrink).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let data = UIGraphicsImageRenderer(size: size, format: format).jpegData(withCompressionQuality: 0.85) { _ in
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".jpg")
        do {
            try data.write(to: file)
        } catch {
            return DispatchQueue.main.async { self.fail(error.localizedDescription) }
        }
        let picked = Picked(url: file.absoluteString, name: name + ".jpg", mime: "image/jpeg", size: data.count)
        DispatchQueue.main.async { self.finish(picked) }
    }
}
