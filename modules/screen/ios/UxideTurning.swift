// For: UxideTurning
import UIKit

@objc(UxideTurning)
final class UxideTurning: NSObject {
    private var isWatching = false

    @objc func lock(_ call: UxideCall) {
        UxideAppDelegate.orientations = switch call.string("orientation") {
        case "Portrait": .portrait
        case "Landscape": .landscape
        default: nil
        }
        // The scene stays as it was turned unless it is asked to go back to how
        // the phone is held.
        var next = UxideAppDelegate.allowed
        if UxideAppDelegate.orientations != nil {
            if !isWatching { UIDevice.current.beginGeneratingDeviceOrientationNotifications() }
            isWatching = true
        } else if next.contains(.portrait), !UIDevice.current.orientation.isLandscape {
            next = .portrait
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows {
                var controller = window.rootViewController
                while let one = controller {
                    one.setNeedsUpdateOfSupportedInterfaceOrientations()
                    controller = one.presentedViewController
                }
            }
            // Refused on an iPad with several windows, where nothing turns.
            #if !targetEnvironment(macCatalyst)
            scene.requestGeometryUpdate(.iOS(interfaceOrientations: next))
            #endif
        }
        call.reply()
    }
}
