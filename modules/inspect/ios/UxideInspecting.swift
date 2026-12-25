// For: UxideInspecting
// A part of the native half of crates/uxide/src/inspect.rs, for debug builds.
import UIKit

@objc(UxideInspecting)
final class UxideInspecting: NSObject {
    /// Lies over everything and takes one touch.
    private final class Glass: UIView {
        var touched: ((CGPoint) -> Void)?

        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
            guard let place = touches.first?.location(in: window) else { return }
            removeFromSuperview()
            touched?(place)
        }
    }

    @objc func pick(_ call: UxideCall) {
        guard let top = call.controller?.view, let window = top.window else { return call.reply([Int]()) }
        let glass = Glass(frame: window.bounds)
        glass.backgroundColor = UIColor.systemBlue.withAlphaComponent(0.08)
        glass.touched = { place in
            var found: [(id: Int, size: CGFloat)] = []
            for case let id as NSNumber in UxideModules.elements.keyEnumerator() {
                guard let view = UxideModules.elements.object(forKey: id), view.isDescendant(of: top), !Self.isHidden(view) else { continue }
                let frame = view.convert(view.bounds, to: window)
                if frame.contains(place) { found.append((id.intValue, frame.width * frame.height)) }
            }
            // Of two that are the same size the later one is inside.
            found.sort { $0.size == $1.size ? $0.id < $1.id : $0.size < $1.size }
            if let id = found.first?.id { Self.mark(id) }
            call.reply(found.map(\.id))
        }
        window.addSubview(glass)
    }

    private static func isHidden(_ view: UIView) -> Bool {
        var next: UIView? = view
        while let now = next {
            if now.isHidden || now.alpha < 0.01 { return true }
            next = now.superview
        }
        return false
    }

    private static func mark(_ id: Int) {
        guard let view = UxideModules.elements.object(forKey: NSNumber(value: id)), let window = view.window else { return }
        let frame = UIView(frame: view.convert(view.bounds, to: window).insetBy(dx: -2, dy: -2))
        frame.isUserInteractionEnabled = false
        frame.layer.borderWidth = 2
        frame.layer.borderColor = UIColor.systemPink.cgColor
        window.addSubview(frame)
        UIView.animate(withDuration: 0.4, delay: 1, animations: { frame.alpha = 0 }, completion: { _ in frame.removeFromSuperview() })
    }

    @objc func mark(_ call: UxideCall) {
        Self.mark(call.int("id"))
        call.reply()
    }
}
