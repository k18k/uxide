import UIKit

/// Five stars to tap. Kovar creates it by name and keeps `value` in sync
/// with a signal: it sets `value`, and hears about taps through `onValue`.
@objc(Rating)
final class Rating: UIStackView {
    @objc var onValue: ((Double) -> Void)?
    @objc var value: Double = 0 { didSet { refresh() } }

    override init(frame: CGRect) {
        super.init(frame: frame)
        spacing = 6
        for number in 1...5 {
            let star = UIButton(type: .system)
            star.tag = number
            star.tintColor = .systemYellow
            star.addAction(UIAction { [weak self] _ in
                self?.value = Double(number)
                self?.onValue?(Double(number))
            }, for: .touchUpInside)
            addArrangedSubview(star)
        }
        addArrangedSubview(UIView())
        refresh()
    }

    required init(coder: NSCoder) { fatalError("Rating is created in code") }

    private func refresh() {
        let size = UIImage.SymbolConfiguration(pointSize: 28)
        for case let star as UIButton in arrangedSubviews {
            let name = Double(star.tag) <= value ? "star.fill" : "star"
            star.setImage(UIImage(systemName: name, withConfiguration: size), for: .normal)
        }
    }
}
