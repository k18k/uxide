// For: UxideButtons UxideWaking
// The native half of `Notification` with buttons in ../mod.rs. The program inside of the app that iOS starts for a
// message has this file too.
import Foundation
import UserNotifications

@objc(UxideButtons)
final class UxideButtons: NSObject {
    struct Button: Decodable {
        let id, label: String
        let is_reply: Bool
    }

    struct Notification: Decodable {
        let id, title, text, link: String
        let seconds: Double
        let buttons: [Button]

        /// Puts it into `content`, and runs `done` once iOS knows the buttons.
        func write(to content: UNMutableNotificationContent, done: @escaping () -> Void) {
            content.title = title
            content.body = text
            if !link.isEmpty { content.userInfo["link"] = link }
            content.userInfo["uxide.id"] = id
            guard !buttons.isEmpty else { return done() }
            content.categoryIdentifier = UxideButtons.category(buttons, done)
        }
    }

    private struct Asked: Decodable { let notification: Notification }

    /// Those of this start of the app: two that come at once must not take each other away.
    private static var own: Set<UNNotificationCategory> = []

    /// iOS knows buttons only as a category that was named before, so each set of them becomes one.
    private static func category(_ buttons: [Button], _ done: @escaping () -> Void) -> String {
        let name = buttons.map { "\($0.is_reply ? "reply" : "button")\t\($0.id)\t\($0.label)" }.joined(separator: "\n")
        let actions = buttons.map {
            $0.is_reply ? UNTextInputNotificationAction(identifier: $0.id, title: $0.label)
                : UNNotificationAction(identifier: $0.id, title: $0.label)
        }
        let center = UNUserNotificationCenter.current()
        center.getNotificationCategories { known in
            DispatchQueue.main.async {
                if known.contains(where: { $0.identifier == name }) { return done() }
                own.insert(UNNotificationCategory(identifier: name, actions: actions, intentIdentifiers: []))
                center.setNotificationCategories(known.union(own))
                // It is there only when iOS has answered once more.
                center.getNotificationCategories { _ in DispatchQueue.main.async(execute: done) }
            }
        }
        return name
    }

    @objc func show(_ call: UxideCall) {
        guard let asked = try? call.decode(Asked.self).notification else { return call.fail("a notification without its text") }
        let content = UNMutableNotificationContent()
        content.sound = .default
        asked.write(to: content) {
            let later = asked.seconds > 0 ? UNTimeIntervalNotificationTrigger(timeInterval: asked.seconds, repeats: false) : nil
            let request = UNNotificationRequest(identifier: asked.id, content: content, trigger: later)
            UNUserNotificationCenter.current().add(request) { error in
                if let error { call.fail(error.localizedDescription) } else { call.reply() }
            }
        }
    }
}
