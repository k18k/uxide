// For: UxideAccessCamera
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import AVFoundation

@objc(UxideAccessCamera)
final class UxideAccessCamera: NSObject {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSCameraUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask") else { return call.reply(status) }
        AVCaptureDevice.requestAccess(for: .video) { _ in call.reply(self.status) }
    }

    private var status: String {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: "granted"
        case .denied: "denied"
        case .restricted: "restricted"
        default: "notAsked"
        }
    }
}
