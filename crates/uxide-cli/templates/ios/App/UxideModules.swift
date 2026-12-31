import UIKit

/// What the app has together with the program that iOS starts for a message of a server.
enum UxideShared {
    /// The id of the app, in both.
    static let id: String = {
        let own = Bundle.main.bundleIdentifier ?? "app"
        return Bundle.main.bundlePath.hasSuffix(".appex") && own.hasSuffix(".wake") ? String(own.dropLast(5)) : own
    }()
    private static let group = Bundle.main.object(forInfoDictionaryKey: "UxideGroup") as? String
    /// Where both have their files; `nil` in an app that has no such program.
    static let folder: URL? = {
        let files = FileManager.default
        guard let place = group.flatMap({ files.containerURL(forSecurityApplicationGroupIdentifier: $0) }) else { return nil }
        let (shared, own) = (place.appendingPathComponent("Library/Application Support"), URL.applicationSupportDirectory)
        // An earlier version of the app had them for itself.
        if !Bundle.main.bundlePath.hasSuffix(".appex"), !files.fileExists(atPath: shared.path), files.fileExists(atPath: own.path) {
            try? files.createDirectory(at: shared.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? files.moveItem(at: own, to: shared)
        }
        return shared
    }()
    static let notes = group.flatMap { UserDefaults(suiteName: $0) }
}

/// One call from Rust to a function of a native module.
///
/// Read the arguments by their names, then answer once with `reply` or
/// `fail`. A function that returns `Events` in Rust may reply many times, and
/// gets `onCancel` when nobody listens any more. Any thread will do.
@objc(UxideCall)
final class UxideCall: NSObject {
    private let arguments: [String: Any]
    private let json: Data
    private let answer: (String) -> Void
    private var cancelled: (() -> Void)?
    private var isOver = false

    init(arguments: String, answer: @escaping (String) -> Void) {
        json = Data(arguments.utf8)
        self.arguments = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any] ?? [:]
        self.answer = answer
    }

    func string(_ name: String) -> String { arguments[name] as? String ?? "" }
    func int(_ name: String) -> Int { (arguments[name] as? NSNumber)?.intValue ?? 0 }
    func double(_ name: String) -> Double { (arguments[name] as? NSNumber)?.doubleValue ?? 0 }
    func object(_ name: String) -> [String: Any]? { arguments[name] as? [String: Any] }
    func bool(_ name: String) -> Bool { (arguments[name] as? NSNumber)?.boolValue ?? false }

    /// The view of an element, given as an `ElementRef`. `nil` once it is gone.
    func view(_ name: String) -> UIView? {
        guard let element = arguments[name] as? [String: Any], let id = element["$element"] as? NSNumber else { return nil }
        return UxideModules.elements.object(forKey: id)
    }

    /// All arguments as a type of yours.
    func decode<T: Decodable>(_ type: T.Type) throws -> T {
        try JSONDecoder().decode(type, from: json)
    }

    func reply<T: Encodable>(_ value: T) {
        do {
            send(String(decoding: try JSONEncoder().encode(["Ok": value]), as: UTF8.self))
        } catch {
            fail("could not write the answer: \(error.localizedDescription)")
        }
    }

    /// For a function that returns nothing.
    func reply() { send("{\"Ok\":null}") }

    func fail(_ message: String) {
        let text = (try? JSONEncoder().encode(["Err": message])) ?? Data("{\"Err\":\"\"}".utf8)
        send(String(decoding: text, as: UTF8.self))
    }

    /// Runs when Rust stops listening: stop sensors, close connections.
    func onCancel(_ stop: @escaping () -> Void) {
        // It may have ended while the user was asked for a permission.
        if isOver { stop() } else { cancelled = stop }
    }

    @objc func cancel() {
        isOver = true
        cancelled?()
        cancelled = nil
    }

    #if !UXIDE_WAKE
    /// The controller on top, for presenting something over the app.
    var controller: UIViewController? {
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
        var top = windows.first?.rootViewController
        while let presented = top?.presentedViewController { top = presented }
        return top
    }
    #endif

    private func send(_ text: String) {
        if Thread.isMainThread { answer(text) } else { DispatchQueue.main.async { self.answer(text) } }
    }
}

/// Finds the module a call from Rust is for. A module is a class marked
/// `@objc(Name)` with functions like `@objc func unlock(_ call: UxideCall)`.
@objc(UxideModules)
final class UxideModules: NSObject {
    private static var modules: [String: NSObject] = [:]
    /// The elements with an `element_ref`, for as long as they exist.
    static let elements = NSMapTable<NSNumber, UIView>.strongToWeakObjects()

    @objc(keep:view:)
    static func keep(_ id: Int, view: UIView) { elements.setObject(view, forKey: NSNumber(value: id)) }

    @objc(view:)
    static func view(_ id: Int) -> UIView? { elements.object(forKey: NSNumber(value: id)) }

    /// Where `data_dir` is, if the app shares it.
    @objc static func sharedFolder() -> NSString? { UxideShared.folder?.path as NSString? }

    /// Sets the direction of every view that is created from now on.
    @objc(turn:)
    static func turn(_ rightToLeft: Bool) {
        UIView.appearance().semanticContentAttribute = rightToLeft ? .forceRightToLeft : .forceLeftToRight
    }

    @objc(call:function:arguments:reply:)
    static func call(
        _ name: String, function: String, arguments: String, reply: @escaping @convention(block) (NSString) -> Void
    ) -> UxideCall {
        let call = UxideCall(arguments: arguments) { reply($0 as NSString) }
        guard let module = modules[name] ?? (NSClassFromString(name) as? NSObject.Type)?.init() else {
            // One that is built on a library of others is only in an app that called it when it was built.
            call.fail(name.hasPrefix("Uxide")
                ? "the app did not use this when it was built: stop `uxide run` and start it again"
                : "no Swift class is marked `@objc(\(name))` and based on NSObject. Its file belongs in the ios folder.")
            return call
        }
        modules[name] = module
        let selector = NSSelectorFromString(function + ":")
        guard module.responds(to: selector) else {
            call.fail("the Swift class has no `@objc func \(function)(_ call: UxideCall)`")
            return call
        }
        module.perform(selector, with: call)
        return call
    }
}

#if !UXIDE_WAKE // which has no screen
extension UxideCall {
    /// Presents a screen of the system in the app's appearance.
    func show(_ screen: UIViewController) {
        let below = controller
        let style = appearance(of: below)
        screen.overrideUserInterfaceStyle = style
        // The sheet around the screen has an appearance of its own.
        if style != .unspecified { screen.presentationController?.traitOverrides.userInterfaceStyle = style }
        screen.view.tintColor = tint(of: below)
        below?.present(screen, animated: true)
    }

    /// The accent of the app's theme, which its screens have as their tint.
    private func tint(of controller: UIViewController?) -> UIColor? {
        var screen = controller
        while let inner = screen?.children.last { screen = inner }
        return screen?.view.tintColor
    }

    /// The appearance the app chose. The app's own controller has it, and that
    /// one is inside the controller of SwiftUI.
    private func appearance(of controller: UIViewController?) -> UIUserInterfaceStyle {
        guard let controller else { return .unspecified }
        if controller.overrideUserInterfaceStyle != .unspecified { return controller.overrideUserInterfaceStyle }
        return controller.children.lazy.map(appearance).first { $0 != .unspecified } ?? .unspecified
    }
}
#endif
