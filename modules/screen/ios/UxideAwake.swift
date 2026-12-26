// For: UxideAwake
import UIKit

@objc(UxideAwake)
final class UxideAwake: NSObject {
    @objc func keep(_ call: UxideCall) {
        UIApplication.shared.isIdleTimerDisabled = call.bool("on")
        call.reply()
    }
}
