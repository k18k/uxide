import Foundation
import UserNotifications

/// iOS starts this program, which is no app and has no screen, for a message of a server with
/// `mutable-content`. What `#[uxide::wake]` has set up says what the user gets to see.
@objc(UxideWake)
final class UxideWake: UNNotificationServiceExtension {
    private var show: ((UNNotificationContent) -> Void)?
    private var sent: UNNotificationContent?

    override func didReceive(_ request: UNNotificationRequest, withContentHandler show: @escaping (UNNotificationContent) -> Void) {
        let content = request.content
        DispatchQueue.main.async {
            self.show = show
            self.sent = content
            UxideBadge.count = nil
            var data: [String: Any] = [:]
            for case let (name as String, value) in content.userInfo where name != "aps" && name != "link" { data[name] = value }
            let message: [String: Any] = [
                "title": content.title, "text": content.body, "link": content.userInfo["link"] as? String ?? "", "data": data,
            ]
            UxideShared.wake("push", message) { self.show(content, $0) }
        }
    }

    /// Some 30 seconds are over: better what the server has said than nothing.
    override func serviceExtensionTimeWillExpire() {
        DispatchQueue.main.async { if let sent = self.sent { self.finish(sent) } }
    }

    private func finish(_ content: UNNotificationContent) {
        show?(content)
        show = nil
    }

    private func show(_ sent: UNNotificationContent, _ answer: [String: Any]) {
        guard let content = sent.mutableCopy() as? UNMutableNotificationContent else { return finish(sent) }
        if let count = UxideBadge.count { content.badge = count as NSNumber }
        switch answer["do"] as? String {
        case "show":
            guard let json = answer["notification"], let data = try? JSONSerialization.data(withJSONObject: json),
                  let notification = try? JSONDecoder().decode(UxideButtons.Notification.self, from: data) else { break }
            // Those of one thing stand together, and iOS lets nobody replace an earlier one from here.
            content.threadIdentifier = notification.id
            return notification.write(to: content) { self.finish(content) }
        case "quiet":
            // Only apps with a permission of Apple may hide it. It makes no sound and lights no screen.
            content.sound = nil
            content.interruptionLevel = .passive
        case "ring":
            if let ring = answer["ring"] as? [String: Any] {
                if !UxideRinging.isKept { UxideRinging.keep(ring) }
                content.title = ring["name"] as? String ?? content.title
                content.body = ring["text"] as? String ?? content.body
                content.userInfo["link"] = ring["link"]
                content.sound = nil
                content.interruptionLevel = .passive
            }
        default: break
        }
        finish(content)
    }
}

/// Here nothing can ring. The app does it when the message for calls has started it.
@objc(UxideRinging)
final class UxideRinging: NSObject {
    /// Whether the Rust code has done it itself, to send the message for calls after that.
    fileprivate static var isKept = false

    static func keep(_ ring: [String: Any]) {
        if let json = try? JSONSerialization.data(withJSONObject: ring) { UxideShared.notes?.set(json, forKey: "uxide.ring") }
    }

    @objc func ring(_ call: UxideCall) {
        if let ring = call.object("ring") {
            Self.keep(ring)
            UxideShared.notes?.synchronize()
            Self.isKept = true
        }
        call.reply()
    }

    @objc func stop(_ call: UxideCall) { call.reply() }
    // The user starts no call from here.
    @objc func call(_ call: UxideCall) { call.reply() }
    @objc func connected(_ call: UxideCall) { call.reply() }
}

/// The number on the icon comes with the message that is being looked at.
@objc(UxideBadge)
final class UxideBadge: NSObject {
    fileprivate static var count: Int?

    @objc func set(_ call: UxideCall) {
        Self.count = Int(call.double("count"))
        call.reply()
    }
}

@objc(UxideWaking)
final class UxideWaking: NSObject {
    @objc func ready(_ call: UxideCall) { call.reply() }
}
