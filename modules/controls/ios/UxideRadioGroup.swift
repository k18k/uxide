// For: UxideRadioGroup
import UIKit

@objc(UxideRadioGroup)
final class UxideRadioGroup: UIStackView {
    private struct Data: Decodable { let titles: [String]; let picked: Int?; let placeholder: String; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            if arrangedSubviews.count != data.titles.count {
                arrangedSubviews.forEach { $0.removeFromSuperview() }
                for index in data.titles.indices { addArrangedSubview(button(index)) }
            }
            for (index, view) in arrangedSubviews.enumerated() {
                guard let button = view as? UIButton else { continue }
                let isPicked = index == data.picked
                button.configuration?.title = data.titles[index]
                button.configuration?.image = UIImage(systemName: isPicked ? "circle.inset.filled" : "circle")
                button.isSelected = isPicked
                button.isEnabled = !data.disabled
            }
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        axis = .vertical
        accessibilityContainerType = .semanticGroup
    }

    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError("not made from a file") }

    private func button(_ index: Int) -> UIButton {
        var look = UIButton.Configuration.plain()
        #if targetEnvironment(macCatalyst)
        let (space, gap) = (3.0, 6.0)
        #else
        let (space, gap) = (11.0, 10.0)
        #endif
        look.imagePadding = gap
        look.contentInsets = NSDirectionalEdgeInsets(top: space, leading: 0, bottom: space, trailing: 0)
        look.background.backgroundColor = .clear
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
            var text = $0
            text.foregroundColor = .label
            return text
        }
        let button = UIButton(configuration: look, primaryAction: UIAction { [weak self] _ in self?.onEvent?("{\"picked\":\(index)}") })
        // AppKit would draw it on a Mac, without these looks.
        button.preferredBehavioralStyle = .pad
        button.contentHorizontalAlignment = .leading
        return button
    }

    override func sizeThatFits(_ size: CGSize) -> CGSize {
        systemLayoutSizeFitting(
            CGSize(width: size.width, height: 0), withHorizontalFittingPriority: .fittingSizeLevel, verticalFittingPriority: .fittingSizeLevel
        )
    }
}
