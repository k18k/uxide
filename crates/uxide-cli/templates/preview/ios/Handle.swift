import UIKit

/// A small button at the edge of the screen, in a window over that of the app. It can be moved
/// out of the way.
@objc(Handle) final class Handle: NSObject {
    private var window: UIWindow?
    private var tapped: (() -> Void)?

    @objc func show(_ call: UxideCall) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let scene = scenes.first else { return call.fail("there is no window") }
        let space = scene.coordinateSpace.bounds
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: space.maxX - 40, y: space.midY - 60, width: 36, height: 36)
        window.windowLevel = .statusBar + 1
        let content = UIViewController()
        let button = UIButton(type: .system)
        button.setImage(UIImage(systemName: "xmark"), for: .normal)
        button.accessibilityLabel = "Leave the preview"
        button.tintColor = .white
        button.backgroundColor = UIColor.black.withAlphaComponent(0.45)
        button.layer.cornerRadius = 18
        button.frame = CGRect(x: 0, y: 0, width: 36, height: 36)
        button.addTarget(self, action: #selector(tap), for: .touchUpInside)
        button.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(drag)))
        content.view.backgroundColor = .clear
        content.view.addSubview(button)
        window.rootViewController = content
        window.isHidden = false
        self.window = window
        tapped = { call.reply() }
        call.onCancel { [weak self] in
            self?.window?.isHidden = true
            self?.window = nil
            self?.tapped = nil
        }
    }

    @objc private func tap() { tapped?() }

    @objc private func drag(_ pan: UIPanGestureRecognizer) {
        guard let window, let space = window.windowScene?.coordinateSpace.bounds else { return }
        let moved = pan.translation(in: nil)
        pan.setTranslation(.zero, in: nil)
        window.center.x = min(max(window.center.x + moved.x, 18), space.maxX - 18)
        window.center.y = min(max(window.center.y + moved.y, 60), space.maxY - 40)
    }
}
