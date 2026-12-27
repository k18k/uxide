import XCTest

/// What only Apple's own test tool can do: tap an icon, scroll, and read the
/// metrics of another app. ios.py starts one test at a time and reads the lines
/// that begin with COMPARE; the metrics are in the result bundle of Xcode.
final class Touch: XCTestCase {
    private struct Target {
        let id: String
        let label: String
        var app: XCUIApplication { XCUIApplication(bundleIdentifier: id) }
    }

    /// `id=label`, one for each app.
    private var targets: [Target] {
        value("APPS").split(separator: ",").map { pair in
            let parts = pair.split(separator: "=").map(String.init)
            return Target(id: parts[0], label: parts[1])
        }
    }

    private func value(_ name: String) -> String { ProcessInfo.processInfo.environment[name] ?? "" }

    override func setUp() { continueAfterFailure = false }

    /// Cold starts in turns, from the tap on the icon to the moment that the app
    /// has written on its screen. Both are read from the clock of the phone.
    func testStarts() throws {
        for number in 0..<(Int(value("STARTS")) ?? 1) {
            for target in targets {
                let app = target.app
                app.terminate()
                let icon = try findIcon(target.label)
                Thread.sleep(forTimeInterval: 1.5)
                let tapped = Date().timeIntervalSince1970 * 1000
                icon.tap()
                let ready = try readyAt(app)
                var line = "{\"app\": \"\(target.id)\", \"number\": \(number), \"tap\": \(ready - tapped)"
                if let begun = processStart(app) { line += ", \"process\": \(ready - begun)" }
                print("COMPARE \(line)}")
                Thread.sleep(forTimeInterval: 1)
            }
        }
    }

    /// The memory of the app after a minute of rest.
    func testMemory() throws {
        let app = targets[0].app
        app.launch()
        _ = try readyAt(app)
        Thread.sleep(forTimeInterval: 60)
        let options = XCTMeasureOptions()
        options.iterationCount = 1
        measure(metrics: [XCTMemoryMetric(application: app)], options: options) { Thread.sleep(forTimeInterval: 1) }
    }

    /// From the first to the last of the 1,000 rows, with the same flings for both.
    func testScroll() throws {
        let app = targets[0].app
        app.launch()
        _ = try readyAt(app)
        // Looking for a row costs the app time, so the flings are counted first.
        // iOS also finds rows that are not on the screen, so `exists` is not enough.
        let last = app.staticTexts.matching(identifier: "Order 1000").firstMatch
        var flings = 0
        while !(last.exists && last.isHittable), flings < 200 {
            fling(app, times: 20)
            flings += 20
        }
        print("COMPARE {\"flings\": \(flings)}")
        let options = XCTMeasureOptions()
        options.iterationCount = Int(value("ROUNDS")) ?? 3
        options.invocationOptions = [.manuallyStart, .manuallyStop]
        var metrics: [XCTMetric] = [XCTOSSignpostMetric.scrollingAndDecelerationMetric]
        if #available(iOS 26.0, *) { metrics.append(XCTHitchMetric(application: app)) }
        measure(metrics: metrics, options: options) {
            app.launch()
            _ = try? readyAt(app)
            startMeasuring()
            fling(app, times: flings)
            stopMeasuring()
        }
    }

    /// Writes down when the strip above the list changes its color, for as long
    /// as there is no file `stop` in the folder. Only for a simulator, which has
    /// the files and the clock of the computer.
    func testWatch() throws {
        let folder = URL(fileURLWithPath: value("FOLDER"))
        let stop = folder.appendingPathComponent("stop").path
        var lines = "", last: [UInt8] = [], looks = 0
        let began = Date()
        while !FileManager.default.fileExists(atPath: stop) {
            let now = Date().timeIntervalSince1970 * 1000
            looks += 1
            guard let picture = XCUIScreen.main.screenshot().image.cgImage else { continue }
            // The lower edge of the strip: React Native shows a banner over the
            // upper part while it loads a change.
            let place = CGRect(x: picture.width * 9 / 10, y: picture.height * 150 / 1000, width: 1, height: 1)
            var color = [UInt8](repeating: 0, count: 4)
            let space = CGColorSpace(name: CGColorSpace.sRGB)!
            let one = CGContext(data: &color, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: space,
                                bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            if let point = picture.cropping(to: place) { one?.draw(point, in: CGRect(x: 0, y: 0, width: 1, height: 1)) }
            if color != last {
                last = color
                lines += "\(now) \(color[0]) \(color[1]) \(color[2])\n"
                try Data(lines.utf8).write(to: folder.appendingPathComponent("colors"), options: .atomic)
            }
        }
        let pause = Date().timeIntervalSince(began) * 1000 / Double(max(looks, 1))
        try Data("\(pause)".utf8).write(to: folder.appendingPathComponent("pause"))
    }

    private func fling(_ app: XCUIApplication, times: Int) {
        let low = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.75))
        let high = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.33))
        for _ in 0..<times {
            low.press(forDuration: 0, thenDragTo: high, withVelocity: 2500, thenHoldForDuration: 0)
        }
    }

    private func readyAt(_ app: XCUIApplication) throws -> Double {
        let text = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Ready at '")).firstMatch
        XCTAssertTrue(text.waitForExistence(timeout: 60), "the app never said that it is ready")
        return try XCTUnwrap(Double(text.label.dropFirst("Ready at ".count)))
    }

    private func findIcon(_ label: String) throws -> XCUICoordinate {
        let home = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        XCUIDevice.shared.press(.home)
        Thread.sleep(forTimeInterval: 1)
        let icon = home.icons.matching(NSPredicate(format: "label == %@", label)).firstMatch
        for _ in 0..<12 {
            if icon.exists, icon.isHittable { return icon.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)) }
            home.swipeLeft()
        }
        throw NSError(domain: "Touch", code: 1, userInfo: [NSLocalizedDescriptionKey: "\(label) is not on the Home Screen"])
    }

    /// When the process of the app began. Only a simulator lets one app ask this
    /// about another.
    private func processStart(_ app: XCUIApplication) -> Double? {
        #if targetEnvironment(simulator)
        guard app.responds(to: NSSelectorFromString("processID")), let pid = app.value(forKey: "processID") as? Int32 else { return nil }
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var place = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
        guard sysctl(&place, 4, &info, &size, nil, 0) == 0, size > 0 else { return nil }
        let time = info.kp_proc.p_starttime
        return Double(time.tv_sec) * 1000 + Double(time.tv_usec) / 1000
        #else
        return nil
        #endif
    }
}
