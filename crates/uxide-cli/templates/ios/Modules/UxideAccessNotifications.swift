// For: UxideAccessNotifications
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import UserNotifications

@objc(UxideAccessNotifications)
final class UxideAccessNotifications: NSObject {
    @objc func access(_ call: UxideCall) {
        guard call.bool("ask") else { return tell(call) }
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in self.tell(call) }
    }

    private func tell(_ call: UxideCall) {
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .notDetermined: call.reply("notAsked")
            case .denied: call.reply("denied")
            default: call.reply("granted")
            }
        }
    }
}
