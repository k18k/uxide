// For: UxideAwake
import UIKit

@objc(UxideAwake)
final class UxideAwake: NSObject {
    /// A Mac does not ask UIKit whether its screen may go dark.
    private var activity: NSObjectProtocol?

    @objc func keep(_ call: UxideCall) {
        if let activity { ProcessInfo.processInfo.endActivity(activity) }
        activity = call.bool("on")
            ? ProcessInfo.processInfo.beginActivity(options: .idleDisplaySleepDisabled, reason: "keep_screen_on")
            : nil
        call.reply()
    }
}
