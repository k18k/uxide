// For: UxideSelect
import UIKit

@objc(UxideSelect)
final class UxideSelect: UIButton {
    private struct Data: Decodable { let titles: [String]; let picked: Int?; let placeholder: String; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            let actions = data.titles.enumerated().map { index, title in
                UIAction(title: title, state: index == data.picked ? .on : .off) { [weak self] _ in
                    self?.onEvent?("{\"picked\":\(index)}")
                }
            }
            menu = UIMenu(options: .singleSelection, children: actions)
            let title = data.picked.map { data.titles[$0] }
            configuration?.title = title ?? data.placeholder
            configuration?.baseForegroundColor = title == nil ? .secondaryLabel : .label
            isEnabled = !data.disabled && !actions.isEmpty
            accessibilityValue = title ?? data.placeholder
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        var look = UIButton.Configuration.gray()
        look.indicator = .popup
        look.titleLineBreakMode = .byTruncatingTail
        #if targetEnvironment(macCatalyst)
        look.contentInsets = NSDirectionalEdgeInsets(top: 5, leading: 10, bottom: 5, trailing: 8)
        // AppKit would draw it, without these looks.
        preferredBehavioralStyle = .pad
        #else
        look.contentInsets = NSDirectionalEdgeInsets(top: 11, leading: 14, bottom: 11, trailing: 14)
        #endif
        configuration = look
        contentHorizontalAlignment = .fill
        showsMenuAsPrimaryAction = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }
}
