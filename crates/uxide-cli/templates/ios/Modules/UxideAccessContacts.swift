// For: UxideAccessContacts
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import Contacts

@objc(UxideAccessContacts)
final class UxideAccessContacts: NSObject {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSContactsUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSContactsUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask") else { return call.reply(status) }
        CNContactStore().requestAccess(for: .contacts) { _, _ in call.reply(self.status) }
    }

    private var status: String {
        switch CNContactStore.authorizationStatus(for: .contacts) {
        case .notDetermined: "notAsked"
        case .denied: "denied"
        case .restricted: "restricted"
        // All of them, or those that the user chose.
        default: "granted"
        }
    }
}
