// For: UxideGuardedSecrets
// A part of the native half of crates/uxide/src/device.rs.
import Foundation
import LocalAuthentication
import Security

/// Secrets in the Keychain that iOS gives out only to the user themself.
@objc(UxideGuardedSecrets)
final class UxideGuardedSecrets: NSObject {
    private func query(_ key: String) -> [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "uxide.guarded." + (Bundle.main.bundleIdentifier ?? "app"),
            kSecAttrAccount: key,
        ]
    }

    @objc func has(_ call: UxideCall) {
        let silent = LAContext()
        silent.interactionNotAllowed = true
        var query = query(call.string("key"))
        query[kSecUseAuthenticationContext] = silent
        let status = SecItemCopyMatching(query as CFDictionary, nil)
        call.reply(status == errSecSuccess || status == errSecInteractionNotAllowed)
    }

    @objc func get(_ call: UxideCall) {
        let question = LAContext()
        guard question.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return call.reply(String?.none) }
        // Without this text iOS closes the app.
        guard question.biometryType != .faceID || Bundle.main.object(forInfoDictionaryKey: "NSFaceIDUsageDescription") != nil else {
            return call.fail("add NSFaceIDUsageDescription under [ios.info] in uxide.toml")
        }
        question.localizedReason = call.string("reason")
        question.localizedCancelTitle = call.string("cancel")
        question.localizedFallbackTitle = ""
        var query = query(call.string("key"))
        query[kSecReturnData] = true
        query[kSecUseAuthenticationContext] = question
        // Waits for the user, so not on the main thread.
        DispatchQueue.global(qos: .userInitiated).async {
            var found: CFTypeRef?
            let status = SecItemCopyMatching(query as CFDictionary, &found)
            let value = status == errSecSuccess ? (found as? Data).map { String(decoding: $0, as: UTF8.self) } : nil
            call.reply(value)
        }
    }

    @objc func set(_ call: UxideCall) {
        // Bound to the faces and fingers of now: a new one makes it unreadable.
        let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, .biometryCurrentSet, nil
        )
        guard let access, LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else {
            return call.fail("Face ID or Touch ID is not set up")
        }
        var query = query(call.string("key"))
        SecItemDelete(query as CFDictionary)
        query[kSecValueData] = Data(call.string("value").utf8)
        query[kSecAttrAccessControl] = access
        let status = SecItemAdd(query as CFDictionary, nil)
        if status == errSecSuccess { return call.reply() }
        call.fail(SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)")
    }

    @objc func remove(_ call: UxideCall) {
        SecItemDelete(query(call.string("key")) as CFDictionary)
        call.reply()
    }
}
