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

final class UxideAppDelegate: NSObject, UIApplicationDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        // By name, since a module the app never calls is not in it.
        (NSClassFromString("UxideNotifications") as? UxideStartsWithApp.Type)?.appStarted()
        return true
    }
}
