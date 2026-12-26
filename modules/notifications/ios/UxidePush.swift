// For: UxidePush
// The native half of `Notifications::register` in ../mod.rs.
import UIKit
import UserNotifications

/// Messages that a server sends through Apple.
@objc(UxidePush)
final class UxidePush: NSObject {
    private struct Token: Encodable {
        let service: String
        let token: String
    }

    private struct Message: Encodable {
        let title: String
        let text: String
        let link: String?
        let data: [String: String]
    }

    private static var token: String?
    /// Those who have asked for the token and wait for it.
    private static var waiting: [UxideCall] = []
    /// Those who hear of every token, and of every message.
    private static var tokenListeners: [UxideCall] = []
    private static var messageListeners: [UxideCall] = []
    /// Whether somebody has said that the message being handed over is not shown.
    private static var isQuiet = false

    @objc func register(_ call: UxideCall) {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
            DispatchQueue.main.async {
                guard granted else { return call.fail("the user does not allow notifications") }
                Self.waiting.append(call)
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    @objc func unregister(_ call: UxideCall) {
        UIApplication.shared.unregisterForRemoteNotifications()
        Self.token = nil
        call.reply()
    }

    @objc func tokens(_ call: UxideCall) {
        Self.tokenListeners.append(call)
        call.onCancel { Self.tokenListeners.removeAll { $0 === call } }
        if let token = Self.token {
            call.reply(Self.written(token))
        } else if UIApplication.shared.isRegisteredForRemoteNotifications {
            // Since an earlier start. Apple wants the app to ask for the token every time, since it may change.
            UIApplication.shared.registerForRemoteNotifications()
        }
    }

    @objc func messages(_ call: UxideCall) {
        Self.messageListeners.append(call)
        call.onCancel { Self.messageListeners.removeAll { $0 === call } }
        UxideNotificationCenter.isShown = Self.isShown
    }

    @objc func quiet(_ call: UxideCall) {
        Self.isQuiet = true
        call.reply()
    }

    fileprivate static func came(_ token: String) {
        let isNew = token != self.token
        self.token = token
        let answered = waiting
        waiting = []
        for call in answered { call.reply(written(token)) }
        if isNew { for call in tokenListeners { call.reply(written(token)) } }
    }

    fileprivate static func failed(_ reason: String) {
        let answered = waiting
        waiting = []
        for call in answered { call.fail(reason) }
    }

    private static func written(_ token: String) -> Token {
        Token(service: isSandbox ? "apns-sandbox" : "apns", token: token)
    }

    /// Whether Apple's server for apps in development knows this app. What Xcode has put on a device carries its
    /// profile; the App Store and TestFlight take it out.
    private static let isSandbox: Bool = {
        #if targetEnvironment(simulator)
        return true
        #else
        guard let path = Bundle.main.path(forResource: "embedded", ofType: "mobileprovision"),
              let profile = FileManager.default.contents(atPath: path) else { return false }
        let entry = "<key>aps-environment</key>\\s*<string>development</string>"
        // The profile is a text inside of a signature.
        return String(decoding: profile, as: UTF8.self).range(of: entry, options: .regularExpression) != nil
        #endif
    }()

    private static func isShown(_ notification: UNNotification) -> Bool {
        let content = notification.request.content
        // Not one that the app has planned itself.
        guard notification.request.trigger is UNPushNotificationTrigger else { return true }
        var data: [String: String] = [:]
        for case let (name as String, value) in content.userInfo where name != "aps" && name != "link" {
            data[name] = text(value)
        }
        let link = content.userInfo["link"] as? String
        let message = Message(title: content.title, text: content.body, link: link, data: data)
        isQuiet = false
        // Rust has heard of it, and may have called `quiet`, when `reply` returns: this is the main thread.
        for call in messageListeners { call.reply(message) }
        return !isQuiet
    }

    /// A text as it is, and anything else as JSON.
    private static func text(_ value: Any) -> String {
        if let text = value as? String { return text }
        let json = try? JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed)
        return json.map { String(decoding: $0, as: UTF8.self) } ?? ""
    }
}

// Only here, so that an app without messages of a server has no trace of them: Apple asks about these functions.
extension UxideAppDelegate {
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        UxidePush.came(token.map { String(format: "%02x", $0) }.joined())
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        UxidePush.failed(error.localizedDescription)
    }
}
