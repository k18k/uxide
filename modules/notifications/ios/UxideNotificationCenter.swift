// For: UxideNotifications UxidePush
// Shared by the native halves of ../mod.rs.
import Foundation
import UserNotifications

/// Shows notifications while the app is open too, and opens their links: those the app has planned and those of a server.
@objc(UxideNotificationCenter)
final class UxideNotificationCenter: NSObject, UNUserNotificationCenterDelegate, UxideStartsWithApp {
    /// Lives as long as the app; the system does not keep it.
    private static let delegate = UxideNotificationCenter()

    /// Whether a notification is shown while the app is in front. Another module may want to decide that.
    static var isShown: (UNNotification) -> Bool = { _ in true }

    static func appStarted() { UNUserNotificationCenter.current().delegate = delegate }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        let decide = { done(Self.isShown(notification) ? [.banner, .list, .sound, .badge] : []) }
        if Thread.isMainThread { decide() } else { DispatchQueue.main.async(execute: decide) }
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let link = response.notification.request.content.userInfo["link"] as? String ?? ""
        if !link.isEmpty { DispatchQueue.main.async { UxideLinks.open(link) } }
        done()
    }
}
