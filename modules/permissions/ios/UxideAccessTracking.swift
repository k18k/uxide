// For: UxideAccessTracking
import AppTrackingTransparency
import Foundation
import UIKit

@objc(UxideAccessTracking)
final class UxideAccessTracking: NSObject {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSUserTrackingUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSUserTrackingUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask"), ATTrackingManager.trackingAuthorizationStatus == .notDetermined else { return tell(call) }
        // iOS asks only while the app is in front, which it is not yet when its
        // first screen is built.
        guard UIApplication.shared.applicationState != .active else { return ask(call) }
        waiting.append(call)
        NotificationCenter.default.addObserver(
            self, selector: #selector(isActive), name: UIApplication.didBecomeActiveNotification, object: nil
        )
    }

    private var waiting: [UxideCall] = []

    @objc private func isActive() {
        NotificationCenter.default.removeObserver(self)
        waiting.forEach(ask)
        waiting = []
    }

    private func ask(_ call: UxideCall) {
        ATTrackingManager.requestTrackingAuthorization { _ in self.tell(call) }
    }

    private func tell(_ call: UxideCall) {
        switch ATTrackingManager.trackingAuthorizationStatus {
        case .authorized: call.reply("granted")
        case .denied: call.reply("denied")
        case .restricted: call.reply("restricted")
        default: call.reply("notAsked")
        }
    }
}
