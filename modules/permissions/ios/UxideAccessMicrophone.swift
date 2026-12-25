// For: UxideAccessMicrophone
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import AVFoundation

@objc(UxideAccessMicrophone)
final class UxideAccessMicrophone: NSObject {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSMicrophoneUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask") else { return call.reply(status) }
        AVCaptureDevice.requestAccess(for: .audio) { _ in call.reply(self.status) }
    }

    private var status: String {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: "granted"
        case .denied: "denied"
        case .restricted: "restricted"
        default: "notAsked"
        }
    }
}
