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

/// A module that plays, for others that use the sound of the phone too.
@objc protocol UxidePlaysSound {
    static var isHeard: Bool { get }
}

final class UxideAppDelegate: NSObject, UIApplicationDelegate {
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
        (NSClassFromString("UxideNotificationCenter") as? UxideStartsWithApp.Type)?.appStarted()
        return true
    }
}
