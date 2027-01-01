import UIKit

/// Hands links to the Rust app, and keeps the one that started the app until
/// the app is there.
enum UxideLinks {
    private static var started = false
    private static var waiting: String?

    static func open(_ link: String) {
        guard started else { return waiting = link }
        NotificationCenter.default.post(name: Notification.Name("UxideOpenLink"), object: link as NSString)
    }

    static func start() {
        started = true
        if let link = waiting { open(link) }
        waiting = nil
    }
}

/// A module that has something to do before the first screen, for example to
/// hear of the notification that opened the app.
@objc protocol UxideStartsWithApp {
    static func appStarted()
}

/// A module that keeps something on top of the first screen.
@objc protocol UxideCoversStart {
    static func cover(_ screen: UIView)
}

/// A module that puts something into the menu bar of a Mac.
@objc protocol UxideFillsMenuBar {
    static var commands: [UIKeyCommand] { get }
}

/// A module that plays, for others that use the sound of the phone too.
@objc protocol UxidePlaysSound {
    static var isHeard: Bool { get }
}

/// A module with a call of the system, for the one with its sound.
@objc protocol UxideHoldsCall {
    /// Runs it once the system has turned the sound on, or says `false` if there is no such call.
    static func whenHeard(_ run: @escaping () -> Void) -> Bool
}

/// The same module, for a test in the simulator.
@objc protocol UxidePressesCalls {
    /// What the user would do on the screen of the system, or `false` if there is no such call.
    static func press(_ what: String) -> Bool
}

/// Starts the Rust app, once: usually when its screen appears, and before that when it has something to do
/// while nobody sees it.
enum UxideFirstScreen {
    private static var hasRun = false
    private static var made: UnsafeMutableRawPointer?

    static func prepare() {
        // With hot reload the code comes from elsewhere.
        guard !hasRun, ProcessInfo.processInfo.environment["UXIDE_HOT"] == nil else { return }
        hasRun = true
        made = uxide_main()
        UxideLinks.start()
    }

    static func take() -> UnsafeMutableRawPointer? {
        hasRun = true
        defer { made = nil }
        return made ?? uxide_main()
    }
}

final class UxideAppDelegate: UIResponder, UIApplicationDelegate {
    #if targetEnvironment(macCatalyst)
    /// The menus of the system, and the shortcuts of the app where people look for them.
    override func buildMenu(with builder: UIMenuBuilder) {
        super.buildMenu(with: builder)
        guard builder.system == .main else { return }
        // It would only say that there is no help. macOS 26 keeps the word, with a search in the menus.
        builder.remove(menu: .help)
        let commands = (NSClassFromString("UxideKeys") as? UxideFillsMenuBar.Type)?.commands ?? []
        if !commands.isEmpty {
            builder.insertChild(UIMenu(options: .displayInline, children: commands), atStartOfMenu: .file)
        }
    }
    #endif

    /// What a screen has asked for with `lock_orientation`, instead of what
    /// `uxide.toml` says.
    static var orientations: UIInterfaceOrientationMask?

    static var allowed: UIInterfaceOrientationMask {
        if let orientations { return orientations }
        let names = Bundle.main.object(forInfoDictionaryKey: "UISupportedInterfaceOrientations") as? [String] ?? []
        var mask: UIInterfaceOrientationMask = []
        if names.contains("UIInterfaceOrientationPortrait") { mask.insert(.portrait) }
        if names.contains("UIInterfaceOrientationPortraitUpsideDown") { mask.insert(.portraitUpsideDown) }
        if names.contains("UIInterfaceOrientationLandscapeLeft") { mask.insert(.landscapeLeft) }
        if names.contains("UIInterfaceOrientationLandscapeRight") { mask.insert(.landscapeRight) }
        return mask.isEmpty ? .allButUpsideDown : mask
    }

    func application(
        _ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?
    ) -> UIInterfaceOrientationMask { Self.allowed }

    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        // By name, since a module the app never calls is not in it.
        for name in ["UxideNotificationCenter", "UxideRinging", "UxideTesting"] {
            (NSClassFromString(name) as? UxideStartsWithApp.Type)?.appStarted()
        }
        return true
    }
}
