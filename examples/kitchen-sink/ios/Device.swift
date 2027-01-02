import UIKit

/// What the report says about the device.
@objc(Device) final class Device: NSObject {
    @objc func about(_ call: UxideCall) {
        var system = utsname()
        uname(&system)
        let model = withUnsafeBytes(of: &system.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        // A simulator gives the processor of the Mac.
        let pretended = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"].map { "\($0) in the simulator" }
        call.reply("\(pretended ?? model), \(UIDevice.current.systemName) \(UIDevice.current.systemVersion)")
    }

    /// Only a browser needs the address of the page.
    @objc func origin(_ call: UxideCall) { call.reply("") }
}
