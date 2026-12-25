// For: UxideBiometrics
// A part of the native half of crates/uxide/src/device.rs.
import Foundation
import LocalAuthentication

/// Face ID and Touch ID.
@objc(UxideBiometrics)
final class UxideBiometrics: NSObject {
    @objc func available(_ call: UxideCall) {
        call.reply(LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil))
    }

    @objc func unlock(_ call: UxideCall) {
        let question = LAContext()
        guard question.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return call.reply(false) }
        // Without this text iOS closes the app.
        guard question.biometryType != .faceID || Bundle.main.object(forInfoDictionaryKey: "NSFaceIDUsageDescription") != nil else {
            return call.fail("add NSFaceIDUsageDescription under [ios.info] in uxide.toml")
        }
        question.localizedFallbackTitle = ""
        question.localizedCancelTitle = call.string("other_way")
        question.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: call.string("reason")) { ok, _ in
            call.reply(ok)
        }
    }
}
