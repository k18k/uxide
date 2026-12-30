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

    @objc func hasCode(_ call: UxideCall) {
        call.reply(LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil))
    }

    @objc func unlock(_ call: UxideCall) {
        let question = LAContext()
        question.localizedFallbackTitle = ""
        question.localizedCancelTitle = call.string("other_way")
        ask(question, .deviceOwnerAuthenticationWithBiometrics, call)
    }

    @objc func unlockWithCode(_ call: UxideCall) {
        ask(LAContext(), .deviceOwnerAuthentication, call)
    }

    private func ask(_ question: LAContext, _ policy: LAPolicy, _ call: UxideCall) {
        guard question.canEvaluatePolicy(policy, error: nil) else { return call.reply(false) }
        // Without this text iOS closes the app.
        guard question.biometryType != .faceID || Bundle.main.object(forInfoDictionaryKey: "NSFaceIDUsageDescription") != nil else {
            return call.fail("add NSFaceIDUsageDescription under [ios.info] in uxide.toml")
        }
        question.evaluatePolicy(policy, localizedReason: call.string("reason")) { ok, _ in
            call.reply(ok)
        }
    }
}
