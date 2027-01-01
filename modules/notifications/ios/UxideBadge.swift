// For: UxideBadge
// The native half of `Notifications::badge` in ../mod.rs. While a message is looked at, the program inside of the
// app that iOS starts for it has its own: crates/uxide-cli/templates/ios-wake.
import Foundation
import UserNotifications

@objc(UxideBadge)
final class UxideBadge: NSObject {
    @objc func set(_ call: UxideCall) {
        // It fails only without the permission, and then there is no number to be wrong.
        UNUserNotificationCenter.current().setBadgeCount(Int(call.double("count"))) { _ in call.reply() }
    }
}
