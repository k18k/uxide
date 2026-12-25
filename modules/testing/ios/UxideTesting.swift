// For: UxideTesting
// A part of the native half of crates/uxide/src/testing.rs. Only an app built
// by `uxide test` contains it.
import UIKit

@objc(UxideTesting)
final class UxideTesting: NSObject {
    private struct Seen: Encodable {
        let text: String
        let label: String
        let field: Bool
        let shown: Bool
        let x: Double
        let y: Double
        let width: Double
        let height: Double
    }

    private weak var focused: UIView?
    /// What `look` has found, for `show`.
    private var views: [UIView] = []

    @objc func clear(_ call: UxideCall) {
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
        let files = FileManager.default
        for folder in [FileManager.SearchPathDirectory.applicationSupportDirectory, .documentDirectory, .cachesDirectory] {
            guard let place = files.urls(for: folder, in: .userDomainMask).first else { continue }
            for file in (try? files.contentsOfDirectory(at: place, includingPropertiesForKeys: nil)) ?? [] {
                try? files.removeItem(at: file)
            }
        }
        call.reply()
    }

    @objc func ready(_ call: UxideCall) { call.reply() }

    @objc func look(_ call: UxideCall) {
        views = []
        var seen: [Seen] = []
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        for window in scenes.flatMap(\.windows).sorted(by: { $0.windowLevel < $1.windowLevel }) where !window.isHidden {
            // The keyboard is a window of its own.
            if NSStringFromClass(type(of: window)).contains("Keyboard") || NSStringFromClass(type(of: window)).contains("TextEffects") { continue }
            walk(window, clip: window.bounds, into: &seen)
        }
        call.reply(seen)
    }

    private func walk(_ view: UIView, clip: CGRect, into seen: inout [Seen]) {
        guard !view.isHidden, view.alpha > 0.01, let window = view.window ?? view as? UIWindow else { return }
        let frame = view.convert(view.bounds, to: window)
        let inside = view.clipsToBounds || view is UIScrollView ? clip.intersection(frame) : clip
        let field = view as? UITextInput != nil && (view is UITextField || view is UITextView)
        let text = switch view {
        case let label as UILabel: label.text ?? label.attributedText?.string ?? ""
        case let field as UITextField: (field.text ?? "").isEmpty ? field.placeholder ?? field.attributedPlaceholder?.string ?? "" : field.text ?? ""
        case let field as UITextView: field.text ?? ""
        default: ""
        }
        let label = view.accessibilityLabel ?? (view as? UITextField)?.placeholder ?? ""
        if !text.isEmpty || !label.isEmpty || field {
            let middle = CGPoint(x: frame.midX, y: frame.midY)
            views.append(view)
            seen.append(Seen(
                text: text, label: label == text ? "" : label, field: field, shown: inside.contains(middle),
                x: middle.x, y: middle.y, width: frame.width, height: frame.height
            ))
        }
        view.subviews.forEach { walk($0, clip: inside, into: &seen) }
    }

    @objc func show(_ call: UxideCall) {
        let index = call.int("index")
        if views.indices.contains(index) {
            let view = views[index]
            var parent = view.superview
            while let next = parent {
                (next as? UIScrollView)?.scrollRectToVisible(view.convert(view.bounds, to: next).insetBy(dx: 0, dy: -40), animated: false)
                parent = next.superview
            }
        }
        call.reply()
    }

    /// Selects what is there, so that the keyboard writes over it.
    @objc func typeText(_ call: UxideCall) {
        UIApplication.shared.sendAction(#selector(UIResponder.selectAll(_:)), to: nil, from: nil, for: nil)
        call.reply()
    }

    @objc func touch(_ call: UxideCall) { call.reply() }
    @objc func failed(_ call: UxideCall) { call.reply() }
}
