// For: UxideNotifications
// The native half of crates/uxide/src/device.rs.
import Foundation
import UserNotifications

/// Notifications the app plans itself.
@objc(UxideNotifications)
final class UxideNotifications: NSObject, UNUserNotificationCenterDelegate, UxideStartsWithApp {
    /// Lives as long as the app, to show notifications while it is open too and to open their links.
    private static let delegate = UxideNotifications()

    static func appStarted() { UNUserNotificationCenter.current().delegate = delegate }

    private var center: UNUserNotificationCenter { .current() }

    @objc func ask(_ call: UxideCall) {
        center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in call.reply(granted) }
    }

    @objc func show(_ call: UxideCall) {
        let content = UNMutableNotificationContent()
        content.title = call.string("title")
        content.body = call.string("text")
        content.sound = .default
        content.userInfo = ["link": call.string("link")]
        let seconds = call.double("seconds")
        let trigger = seconds > 0 ? UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false) : nil
        center.add(UNNotificationRequest(identifier: call.string("id"), content: content, trigger: trigger)) { error in
            if let error { call.fail(error.localizedDescription) } else { call.reply() }
        }
    }

    @objc func cancel(_ call: UxideCall) {
        center.removePendingNotificationRequests(withIdentifiers: [call.string("id")])
        center.removeDeliveredNotifications(withIdentifiers: [call.string("id")])
        call.reply()
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) { done([.banner, .list, .sound]) }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let link = response.notification.request.content.userInfo["link"] as? String ?? ""
        if !link.isEmpty { DispatchQueue.main.async { UxideLinks.open(link) } }
        done()
    }
}
