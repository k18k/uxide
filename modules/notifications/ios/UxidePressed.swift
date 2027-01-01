// For: UxidePressed
// The native half of `Notifications::on_button` in ../mod.rs.
import UIKit
import UserNotifications

@objc(UxidePressed)
final class UxidePressed: NSObject, UxideHearsButtons {
    /// Only there for the name: an app that calls it has this file.
    @objc func ready(_ call: UxideCall) { call.reply() }

    /// On the main thread. iOS has started the app for it, if it was closed.
    static func pressed(_ response: UNNotificationResponse, done: @escaping () -> Void) {
        let request = response.notification.request
        let pressed = [
            "id": request.content.userInfo["uxide.id"] as? String ?? request.identifier,
            "button": response.actionIdentifier,
            "text": (response as? UNTextInputNotificationResponse)?.userText ?? "",
            "link": request.content.userInfo["link"] as? String ?? "",
        ]
        let work = UIApplication.shared.beginBackgroundTask()
        UxideShared.wake("button", pressed) { _ in
            done()
            UIApplication.shared.endBackgroundTask(work)
        }
    }
}
