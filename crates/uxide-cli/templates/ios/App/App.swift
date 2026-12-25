import SwiftUI

@main
struct UxideApp: App {
    @UIApplicationDelegateAdaptor(UxideAppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup {
            ContentView()
                // Links to the app, from other apps and from the web.
                .onOpenURL { url in UxideLinks.open(url.absoluteString) }
        }
    }
}
