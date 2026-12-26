// For: UxideProgressBar
import UIKit

/// `UIProgressView` cannot say that it does not know how much is left.
@objc(UxideProgressBar)
final class UxideProgressBar: UIView {
    private struct Data: Decodable { let value: Double? }

    private let bar = UIView()
    private var value: Double?

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            let moves = value != nil && window != nil
            value = data.value
            accessibilityValue = value.map { NumberFormatter.localizedString(from: NSNumber(value: $0), number: .percent) }
            if moves { UIView.animate(withDuration: 0.2) { self.place() } } else { place() }
            run()
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .tertiarySystemFill
        clipsToBounds = true
        addSubview(bar)
        isAccessibilityElement = true
        accessibilityTraits = .updatesFrequently
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    override func sizeThatFits(_ size: CGSize) -> CGSize { CGSize(width: size.width, height: 4) }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.cornerRadius = bounds.height / 2
        place()
        run()
    }

    override func tintColorDidChange() {
        super.tintColorDidChange()
        bar.backgroundColor = tintColor
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        bar.backgroundColor = tintColor
        run()
    }

    private func place() {
        let width = bounds.width * (value ?? 0.4)
        let isTurned = effectiveUserInterfaceLayoutDirection == .rightToLeft
        bar.frame = CGRect(x: isTurned ? bounds.width - width : 0, y: 0, width: width, height: bounds.height)
        bar.layer.cornerRadius = bounds.height / 2
    }

    /// Without a value a piece of the bar runs through it.
    private func run() {
        guard value == nil, window != nil, bounds.width > 0 else { return bar.layer.removeAnimation(forKey: "run") }
        if bar.layer.animation(forKey: "run") != nil { return }
        let run = CABasicAnimation(keyPath: "position.x")
        (run.fromValue, run.toValue) = (-bar.frame.width / 2, bounds.width + bar.frame.width / 2)
        run.duration = UIAccessibility.isReduceMotionEnabled ? 4 : 1.4
        run.repeatCount = .infinity
        run.isRemovedOnCompletion = false
        bar.layer.add(run, forKey: "run")
    }
}
