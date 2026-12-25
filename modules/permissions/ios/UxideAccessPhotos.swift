// For: UxideAccessPhotos
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import Photos

@objc(UxideAccessPhotos)
final class UxideAccessPhotos: NSObject {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSPhotoLibraryUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSPhotoLibraryUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask") else { return call.reply(name(PHPhotoLibrary.authorizationStatus(for: .readWrite))) }
        PHPhotoLibrary.requestAuthorization(for: .readWrite) { call.reply(self.name($0)) }
    }

    private func name(_ status: PHAuthorizationStatus) -> String {
        switch status {
        case .authorized, .limited: "granted"
        case .denied: "denied"
        case .restricted: "restricted"
        default: "notAsked"
        }
    }
}
