// For: UxideCheckbox
import UIKit

/// iOS has no checkbox of its own. This one looks like those in its Reminders, and on a Mac like
/// those there.
@objc(UxideCheckbox)
final class UxideCheckbox: UIButton {
    private struct Data: Decodable { let checked: Bool; let title: String; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?
    private var isChecked = false
    #if targetEnvironment(macCatalyst)
    private static let (shape, space, gap) = ("square", 3.0, 6.0)
    #else
    private static let (shape, space, gap) = ("circle", 11.0, 10.0)
    #endif

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            isChecked = data.checked
            configuration?.title = data.title
            configuration?.image = UIImage(systemName: isChecked ? "checkmark.\(Self.shape).fill" : Self.shape)
            isEnabled = !data.disabled
            accessibilityValue = isChecked ? "1" : "0"
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        var look = UIButton.Configuration.plain()
        look.imagePadding = Self.gap
        look.contentInsets = NSDirectionalEdgeInsets(top: Self.space, leading: 0, bottom: Self.space, trailing: 0)
        look.background.backgroundColor = .clear
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
            var text = $0
            text.foregroundColor = .label
            return text
        }
        // AppKit would draw it on a Mac, without these looks. Elsewhere it is this way anyway.
        preferredBehavioralStyle = .pad
        configuration = look
        contentHorizontalAlignment = .leading
        accessibilityTraits = .toggleButton
        addTarget(self, action: #selector(tapped), for: .touchUpInside)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    @objc private func tapped() { onEvent?("{\"checked\":\(!isChecked)}") }
}
