import SwiftUI

@main
struct UxideApp: App {
    var body: some Scene {
        WindowGroup {
            ContentView()
                // Links to the app, from other apps and from the web. The Rust
                // side listens for this notification.
                .onOpenURL { url in
                    NotificationCenter.default.post(
                        name: Notification.Name("UxideOpenLink"),
                        object: url.absoluteString as NSString
                    )
                }
        }
    }
}
