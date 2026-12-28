// For: UxideSecrets
// The native half of ../mod.rs.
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
        #if DEBUG && targetEnvironment(macCatalyst)
        case (errSecItemNotFound, _), (errSecMissingEntitlement, _): call.reply(unsigned[call.string("key")])
        #else
        case (errSecItemNotFound, _): call.reply(String?.none)
        #endif
        default: call.fail(message(status))
        }
    }

    @objc func set(_ call: UxideCall) {
        var query = query(call.string("key"))
        SecItemDelete(query as CFDictionary)
        query[kSecValueData] = Data(call.string("value").utf8)
        query[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(query as CFDictionary, nil)
        #if DEBUG && targetEnvironment(macCatalyst)
        if status == errSecMissingEntitlement {
            print("Secrets are kept in a plain file: the Keychain of a Mac is only for apps signed with `team` under [ios] in uxide.toml.")
            unsigned[call.string("key")] = call.string("value")
            return call.reply()
        }
        #endif
        if status == errSecSuccess { call.reply() } else { call.fail(message(status)) }
    }

    @objc func remove(_ call: UxideCall) {
        SecItemDelete(query(call.string("key")) as CFDictionary)
        #if DEBUG && targetEnvironment(macCatalyst)
        unsigned[call.string("key")] = nil
        #endif
        call.reply()
    }

    #if DEBUG && targetEnvironment(macCatalyst)
    /// For trying an app that nobody has signed yet. A released one has no such place.
    private var unsigned: [String: String] {
        get { UserDefaults.standard.dictionary(forKey: "uxide.unsigned secrets") as? [String: String] ?? [:] }
        set { UserDefaults.standard.set(newValue, forKey: "uxide.unsigned secrets") }
    }
    #endif

    private func message(_ status: OSStatus) -> String {
        #if targetEnvironment(macCatalyst)
        if status == errSecMissingEntitlement { return "the Keychain of a Mac wants a signed app: set `team` under [ios] in uxide.toml" }
        #endif
        return SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)"
    }
}
