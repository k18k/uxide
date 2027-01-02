// For: UxideAppSettings
import UIKit

@objc(UxideAppSettings)
final class UxideAppSettings: NSObject {
    @objc func open(_ call: UxideCall) {
        #if targetEnvironment(macCatalyst)
        // A Mac has no page for one app. This one lists what each app may use.
        let address = "x-apple.systempreferences:com.apple.preference.security?Privacy"
        #else
        let address = UIApplication.openSettingsURLString
        #endif
        if let url = URL(string: address) { UIApplication.shared.open(url) }
        call.reply()
    }
}
