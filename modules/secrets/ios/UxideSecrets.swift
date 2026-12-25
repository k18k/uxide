// For: UxideSecrets
// The native half of crates/uxide/src/device.rs.
import Foundation
import Security

/// Secrets in the Keychain. They stay on this device.
@objc(UxideSecrets)
final class UxideSecrets: NSObject {
    private func query(_ key: String) -> [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "uxide." + (Bundle.main.bundleIdentifier ?? "app"),
            kSecAttrAccount: key,
        ]
    }

    @objc func get(_ call: UxideCall) {
        var query = query(call.string("key"))
        query[kSecReturnData] = true
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        switch (status, found as? Data) {
        case (errSecSuccess, let data?): call.reply(String(decoding: data, as: UTF8.self))
        case (errSecItemNotFound, _): call.reply(String?.none)
        default: call.fail(message(status))
        }
    }

    @objc func set(_ call: UxideCall) {
        var query = query(call.string("key"))
        SecItemDelete(query as CFDictionary)
        query[kSecValueData] = Data(call.string("value").utf8)
        query[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(query as CFDictionary, nil)
        if status == errSecSuccess { call.reply() } else { call.fail(message(status)) }
    }

    @objc func remove(_ call: UxideCall) {
        SecItemDelete(query(call.string("key")) as CFDictionary)
        call.reply()
    }

    private func message(_ status: OSStatus) -> String {
        SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)"
    }
}
