import XCTest

/// Real touches for `uxide test`. It takes one order after the other from the
/// folder MAILBOX: `1.json`, answered with `1.done`, then `2.json`…
final class Touch: XCTestCase {
    func testOrders() throws {
        let mailbox = URL(fileURLWithPath: ProcessInfo.processInfo.environment["MAILBOX"]!)
        // The first order says which one.
        var app: XCUIApplication!
        for number in 1... {
            let order = mailbox.appendingPathComponent("\(number).json")
            while !FileManager.default.fileExists(atPath: order.path) {
                // Nobody will write any more.
                guard FileManager.default.fileExists(atPath: mailbox.path) else { return }
                Thread.sleep(forTimeInterval: 0.02)
            }
            let content = try JSONSerialization.jsonObject(with: Data(contentsOf: order)) as? [String: Any] ?? [:]
            let problem = run(content, &app)
            try Data(problem.utf8).write(to: mailbox.appendingPathComponent("\(number).done"), options: .atomic)
        }
    }

    private func run(_ order: [String: Any], _ app: inout XCUIApplication!) -> String {
        func number(_ name: String) -> Double { (order[name] as? NSNumber)?.doubleValue ?? 0 }
        func text(_ name: String) -> String { order[name] as? String ?? "" }
        var place: XCUICoordinate {
            app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: number("x"), dy: number("y")))
        }
        switch text("act") {
        case "launch":
            app = XCUIApplication(bundleIdentifier: text("id"))
            app.launchEnvironment = order["env"] as? [String: String] ?? [:]
            app.launch()
        case "tap": place.tap()
        case "press": place.press(forDuration: 0.9)
        case "tap_system":
            let names = order["names"] as? [String] ?? []
            let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
            let leaves = (order["leaves"] as? NSNumber)?.boolValue ?? false
            if leaves {
                // What comes stands at the top for a few seconds only.
                XCUIDevice.shared.press(.home)
                let banner = system.descendants(matching: .any)["NotificationShortLookView"].firstMatch
                guard banner.waitForExistence(timeout: 30) else { return "no notification came" }
                Thread.sleep(forTimeInterval: 1)
                banner.tap()
                return ""
            }
            for _ in 0..<20 {
                for (screen, name) in [system, app!].flatMap({ screen in names.map { (screen, $0) } }) {
                    let found = screen.descendants(matching: .any).matching(identifier: name).allElementsBoundByIndex
                    if let element = found.last(where: \.isHittable) {
                        element.tap()
                        return ""
                    }
                }
                Thread.sleep(forTimeInterval: 0.25)
            }
            return "the system shows nothing that is called \(names.joined(separator: " or "))"
        case "type":
            // An empty text deletes what is selected.
            app.typeText(text("text").isEmpty ? XCUIKeyboardKey.delete.rawValue : text("text"))
        case "return": app.typeText("\n")
        case "key":
            func held(_ name: String) -> Bool { (order[name] as? NSNumber)?.boolValue ?? false }
            var flags: XCUIElement.KeyModifierFlags = []
            if held("ctrl") { flags.insert(.command) }
            if held("shift") { flags.insert(.shift) }
            if held("alt") { flags.insert(.option) }
            let names: [String: XCUIKeyboardKey] = [
                "Enter": .return, "Backspace": .delete, "Delete": .forwardDelete, "Escape": .escape, "Tab": .tab,
                "Up": .upArrow, "Down": .downArrow, "Left": .leftArrow, "Right": .rightArrow,
                "Home": .home, "End": .end, "PageUp": .pageUp, "PageDown": .pageDown,
            ]
            if let key = names[text("key")] { app.typeKey(key, modifierFlags: flags) }
            else { app.typeKey(text("key").lowercased(), modifierFlags: flags) }
        case "back":
            let button = app.navigationBars.buttons.element(boundBy: 0)
            guard button.exists else { return "there is no back button" }
            button.tap()
        case "screenshot":
            let picture = XCUIScreen.main.screenshot().pngRepresentation
            do { try picture.write(to: URL(fileURLWithPath: text("path"))) } catch { return error.localizedDescription }
        case let other: return "unknown order \(other)"
        }
        return ""
    }
}
