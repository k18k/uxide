import UIKit

/// The stepper of iOS, with a number from 0 to 5. Uxide creates it by its name, sets `value` when the signal
/// changes, and hears of taps through `onValue`.
@objc(Steps) final class Steps: UIStepper {
    @objc var onValue: ((Double) -> Void)?

    override init(frame: CGRect) {
        super.init(frame: frame)
        maximumValue = 5
        addAction(UIAction { [weak self] _ in self.map { $0.onValue?($0.value) } }, for: .valueChanged)
    }

    required init?(coder: NSCoder) { fatalError("Steps is created in code") }
}
