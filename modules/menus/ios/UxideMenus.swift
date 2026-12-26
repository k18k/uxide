// For: UxideMenus
import UIKit

@objc(UxideMenus)
final class UxideMenus: NSObject {
    private struct Item: Decodable { let title: String; let destructive, disabled, checked: Bool }
    private struct Arguments: Decodable { let items: [Item]; let tap: Bool }

    @objc func attach(_ call: UxideCall) {
        guard let view = call.view("view"), let arguments = try? call.decode(Arguments.self) else { return }
        let menu = UIMenu(children: arguments.items.enumerated().map { index, item in
            var attributes: UIMenuElement.Attributes = []
            if item.destructive { attributes.insert(.destructive) }
            if item.disabled { attributes.insert(.disabled) }
            return UIAction(title: item.title, attributes: attributes, state: item.checked ? .on : .off) { _ in call.reply(index) }
        })
        if !arguments.tap {
            let press = LongPress(menu)
            let interaction = UIContextMenuInteraction(delegate: press)
            view.addInteraction(interaction)
            call.onCancel { [weak view] in
                // Also keeps the delegate, which the interaction does not.
                _ = press
                view?.removeInteraction(interaction)
            }
            return
        }
        let button: UIButton
        if let own = view as? UIButton {
            button = own
        } else {
            // Over the whole container, which itself cannot open a menu.
            button = UIButton(frame: view.bounds)
            button.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            button.accessibilityLabel = view.accessibilityLabel ?? Self.text(in: view)
            view.addSubview(button)
        }
        button.menu = menu
        button.showsMenuAsPrimaryAction = true
        call.onCancel { [weak button, weak view] in
            if button !== view { button?.removeFromSuperview() } else { button?.menu = nil }
        }
    }

    private static func text(in view: UIView) -> String? {
        if let label = view as? UILabel { return label.text }
        return view.subviews.lazy.compactMap(text).first
    }

    private final class LongPress: NSObject, UIContextMenuInteractionDelegate {
        private let menu: UIMenu

        init(_ menu: UIMenu) { self.menu = menu }

        func contextMenuInteraction(_: UIContextMenuInteraction, configurationForMenuAtLocation _: CGPoint) -> UIContextMenuConfiguration? {
            UIContextMenuConfiguration(actionProvider: { [menu] _ in menu })
        }
    }
}
