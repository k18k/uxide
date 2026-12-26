// For: UxideSlider
import UIKit

@objc(UxideSlider)
final class UxideSlider: UISlider {
    private struct Data: Decodable { let value, min, max, step: Double; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?
    private var step = 0.0

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            step = data.step
            (minimumValue, maximumValue) = (Float(data.min), Float(data.max))
            isEnabled = !data.disabled
            // The finger knows better where it is.
            if !isTracking { value = Float(data.value) }
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        addTarget(self, action: #selector(moved), for: .valueChanged)
        addTarget(self, action: #selector(released), for: [.touchUpInside, .touchUpOutside, .touchCancel])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    @objc private func moved() {
        if step > 0 {
            let steps = ((Double(value) - Double(minimumValue)) / step).rounded()
            value = min(Float(Double(minimumValue) + steps * step), maximumValue)
        }
        // A screen reader moves it without a finger.
        onEvent?("{\"\(isTracking ? "value" : "released")\":\(Double(value))}")
    }

    @objc private func released() { onEvent?("{\"released\":\(Double(value))}") }

    override func accessibilityIncrement() { change(by: 1) }
    override func accessibilityDecrement() { change(by: -1) }

    /// One step, or a tenth of the way.
    private func change(by steps: Double) {
        value += Float(steps * max(step, Double(maximumValue - minimumValue) / 10))
        moved()
    }
}
