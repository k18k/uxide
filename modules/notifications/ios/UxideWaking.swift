// For: UxideWaking
// The native half of `Notifications::on_wake` in ../mod.rs. The rest is in the program inside of the app that
// iOS starts for a message: crates/uxide-cli/templates/ios-wake.
import Foundation

@objc(UxideWaking)
final class UxideWaking: NSObject {
    /// Only there for the name: an app that calls it gets that program.
    @objc func ready(_ call: UxideCall) { call.reply() }
}
