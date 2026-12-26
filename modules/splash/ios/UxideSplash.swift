// For: UxideSplash
import UIKit

/// iOS takes the launch screen away with the first picture of the app, so this
/// puts the same one on top of it.
@objc(UxideSplash)
final class UxideSplash: NSObject, UxideCoversStart {
    private static var isKept = false
    private static var cover: UIView?

    @objc func keep(_ call: UxideCall) {
        Self.isKept = true
        call.reply()
    }

    @objc func hide(_ call: UxideCall) {
        Self.isKept = false
        call.reply()
        guard let cover = Self.cover else { return }
        Self.cover = nil
        UIView.animate(withDuration: UIAccessibility.isReduceMotionEnabled ? 0 : 0.2) { cover.alpha = 0 } completion: { _ in
            cover.removeFromSuperview()
        }
    }

    static func cover(_ screen: UIView) {
        cover?.removeFromSuperview()
        cover = nil
        guard isKept else { return }
        let view = launchScreen()
        view.frame = screen.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.accessibilityViewIsModal = true
        screen.addSubview(view)
        cover = view
    }

    private static func launchScreen() -> UIView {
        let own = Bundle.main.object(forInfoDictionaryKey: "UILaunchStoryboardName") as? String
        if let own, let view = UIStoryboard(name: own, bundle: nil).instantiateInitialViewController()?.view { return view }
        let view = UIImageView(image: UIImage(named: "Splash"))
        view.contentMode = .center
        view.backgroundColor = UIColor(named: "SplashBackground") ?? .systemBackground
        view.isUserInteractionEnabled = true
        return view
    }
}
