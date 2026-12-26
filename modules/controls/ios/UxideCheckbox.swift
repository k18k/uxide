// For: UxideCheckbox
import UIKit

/// iOS has no checkbox of its own. This one looks like those in its Reminders.
@objc(UxideCheckbox)
final class UxideCheckbox: UIButton {
    private struct Data: Decodable { let checked: Bool; let title: String; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?
    private var isChecked = false

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            isChecked = data.checked
            configuration?.title = data.title
            configuration?.image = UIImage(systemName: isChecked ? "checkmark.circle.fill" : "circle")
            isEnabled = !data.disabled
            accessibilityValue = isChecked ? "1" : "0"
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        var look = UIButton.Configuration.plain()
        look.imagePadding = 10
        look.contentInsets = NSDirectionalEdgeInsets(top: 11, leading: 0, bottom: 11, trailing: 0)
        look.background.backgroundColor = .clear
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
            var text = $0
            text.foregroundColor = .label
            return text
        }
        configuration = look
        contentHorizontalAlignment = .leading
        accessibilityTraits = .toggleButton
        addTarget(self, action: #selector(tapped), for: .touchUpInside)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    @objc private func tapped() { onEvent?("{\"checked\":\(!isChecked)}") }
}
