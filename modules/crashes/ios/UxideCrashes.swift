// For: UxideCrashes
// A part of the native half of crates/uxide/src/release.rs.
import Foundation

/// Writes down exceptions of Objective-C code that nobody handles.
@objc(UxideCrashes)
final class UxideCrashes: NSObject {
    private static var file = ""
    private static var about: [String: Any] = [:]
    private static var before: NSUncaughtExceptionHandler?

    @objc func watch(_ call: UxideCall) {
        Self.file = call.string("file")
        Self.about = (try? JSONSerialization.jsonObject(with: Data(call.string("about").utf8))) as? [String: Any] ?? [:]
        // Another library may want to know too.
        if Self.before == nil { Self.before = NSGetUncaughtExceptionHandler() }
        NSSetUncaughtExceptionHandler { exception in
            var report = UxideCrashes.about
            report["message"] = "\(exception.name.rawValue): \(exception.reason ?? "")\n" + exception.callStackSymbols.joined(separator: "\n")
            report["ended"] = true
            report["time"] = Date().timeIntervalSince1970 * 1000
            let json = try? JSONSerialization.data(withJSONObject: report)
            try? json?.write(to: URL(fileURLWithPath: UxideCrashes.file))
            UxideCrashes.before?(exception)
        }
        call.reply()
    }
}
