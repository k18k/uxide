// For: UxideKeys
import UIKit

/// Hears the keys of a connected keyboard.
///
/// UIKit gives keys to the first responder. While the user writes that is the
/// text field, and otherwise an empty view of this module.
@objc(UxideKeys)
final class UxideKeys: NSObject, UxideFillsMenuBar {
    private struct Event: Encodable { let key: String; let ctrl, shift, alt, field: Bool }
    fileprivate struct Shortcut: Decodable { let key, name: String; let ctrl, shift, alt: Bool }
    private struct Shown: Decodable { let shortcuts: [Shortcut] }

    fileprivate static weak var current: UxideKeys?
    fileprivate static weak var responder: UIResponder?

    private var call: UxideCall?
    private var isTaken = false
    private let catcher = KeyCatcher()
    private var commands: [UIKeyCommand] = []
    /// On a Mac those with ⌘ or ⌥ stand in the menu bar, which finds their keys by itself.
    private var inMenuBar: [UIKeyCommand] = []
    static var commands: [UIKeyCommand] { current?.inMenuBar ?? [] }
    private weak var root: UIViewController?

    @objc func listen(_ call: UxideCall) {
        self.call = call
        Self.current = self
        for name in [
            UITextField.textDidEndEditingNotification, UITextView.textDidEndEditingNotification,
            UIWindow.didBecomeKeyNotification, UIApplication.didBecomeActiveNotification,
        ] {
            NotificationCenter.default.addObserver(self, selector: #selector(takeOver), name: name, object: nil)
        }
        takeOver()
    }

    @objc func taken(_ call: UxideCall) {
        isTaken = true
        call.reply()
    }

    /// Hands the shortcuts to the system, which lists them while ⌘ is held.
    @objc func show(_ call: UxideCall) {
        commands = ((try? call.decode(Shown.self).shortcuts) ?? []).map(command)
        #if targetEnvironment(macCatalyst)
        // Two screens may have the same one, and a menu takes each only once.
        var seen: Set<[String]> = []
        let once = commands.filter { seen.insert($0.propertyList as? [String] ?? []).inserted }
        inMenuBar = once.filter { !$0.modifierFlags.isDisjoint(with: [.command, .alternate]) }
        commands = once.filter { $0.modifierFlags.isDisjoint(with: [.command, .alternate]) }
        UIMenuSystem.main.setNeedsRebuild()
        #endif
        attach()
        call.reply()
    }

    private func command(_ shortcut: Shortcut) -> UIKeyCommand {
        var held: UIKeyModifierFlags = []
        if shortcut.ctrl { held.insert(.command) }
        if shortcut.shift { held.insert(.shift) }
        if shortcut.alt { held.insert(.alternate) }
        let input = KeyCatcher.inputs[shortcut.key] ?? shortcut.key.lowercased()
        let event = [shortcut.key, shortcut.ctrl ? "1" : "", shortcut.shift ? "1" : "", shortcut.alt ? "1" : ""]
        let command = UIKeyCommand(
            title: shortcut.name, action: #selector(UIViewController.uxideShortcut), input: input, modifierFlags: held, propertyList: event
        )
        command.discoverabilityTitle = shortcut.name
        return command
    }

    /// Later, since a field that ends may be followed by another one.
    @objc private func takeOver() {
        DispatchQueue.main.async { [self] in
            attach()
            if firstResponder == nil { catcher.becomeFirstResponder() }
        }
    }

    /// The app's own controller. What a sheet shows has it above itself in the
    /// chain of responders, so its commands work there too.
    private func attach() {
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
        guard let root = windows.first?.rootViewController else { return }
        self.root?.keyCommands?.forEach { self.root?.removeKeyCommand($0) }
        self.root = root
        commands.forEach(root.addKeyCommand)
        // The outermost view belongs to SwiftUI, which wants no other views in it.
        let home: UIView = root.children.first?.view ?? root.view
        if catcher.superview !== home { home.addSubview(catcher) }
    }

    private var firstResponder: UIResponder? {
        Self.responder = nil
        UIApplication.shared.sendAction(#selector(UIResponder.uxideNoteResponder), to: nil, from: nil, for: nil)
        // Without one the search ends at the app.
        return Self.responder is UIApplication ? nil : Self.responder
    }

    fileprivate func run(_ command: UIKeyCommand) {
        guard let event = command.propertyList as? [String], event.count == 4 else { return }
        let isField = firstResponder is UITextInput
        hear(event[0], ctrl: !event[1].isEmpty, shift: !event[2].isEmpty, alt: !event[3].isEmpty, field: isField)
    }

    /// Whether the system finds this key among the shortcuts by itself.
    fileprivate func isShortcut(_ key: UIKey) -> Bool {
        let held = key.modifierFlags.intersection([.command, .shift, .alternate])
        return (commands + inMenuBar).contains { $0.modifierFlags == held && $0.input?.lowercased() == key.charactersIgnoringModifiers.lowercased() }
    }

    @discardableResult
    fileprivate func hear(_ key: String, ctrl: Bool, shift: Bool, alt: Bool, field: Bool = false) -> Bool {
        isTaken = false
        call?.reply(Event(key: key, ctrl: ctrl, shift: shift, alt: alt, field: field))
        return isTaken
    }
}

extension UIResponder {
    @objc fileprivate func uxideNoteResponder() { UxideKeys.responder = self }
}

extension UIViewController {
    @objc fileprivate func uxideShortcut(_ command: UIKeyCommand) { UxideKeys.current?.run(command) }
}

extension UxideAppDelegate {
    /// What is chosen in the menu bar arrives here also when nothing in the window has the focus.
    @objc fileprivate func uxideShortcut(_ command: UIKeyCommand) { UxideKeys.current?.run(command) }
}

private final class KeyCatcher: UIView {
    static let inputs = [
        "Enter": "\r", "Backspace": "\u{8}", "Delete": UIKeyCommand.inputDelete, "Escape": UIKeyCommand.inputEscape, "Tab": "\t",
        "Up": UIKeyCommand.inputUpArrow, "Down": UIKeyCommand.inputDownArrow,
        "Left": UIKeyCommand.inputLeftArrow, "Right": UIKeyCommand.inputRightArrow,
        "Home": UIKeyCommand.inputHome, "End": UIKeyCommand.inputEnd,
        "PageUp": UIKeyCommand.inputPageUp, "PageDown": UIKeyCommand.inputPageDown,
    ]

    private static let names: [UIKeyboardHIDUsage: String] = [
        .keyboardReturnOrEnter: "Enter", .keypadEnter: "Enter", .keyboardDeleteOrBackspace: "Backspace",
        .keyboardDeleteForward: "Delete", .keyboardEscape: "Escape", .keyboardTab: "Tab",
        .keyboardUpArrow: "Up", .keyboardDownArrow: "Down", .keyboardLeftArrow: "Left", .keyboardRightArrow: "Right",
        .keyboardHome: "Home", .keyboardEnd: "End", .keyboardPageUp: "PageUp", .keyboardPageDown: "PageDown",
    ]

    override var canBecomeFirstResponder: Bool { true }
    /// Without one of its own iOS shows the keyboard for it when a menu opens.
    private let nothing = UIView()
    override var inputView: UIView? { nothing }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let left = presses.filter { !hear($0) }
        if !left.isEmpty { super.pressesBegan(left, with: event) }
    }

    private func hear(_ press: UIPress) -> Bool {
        guard let key = press.key, let keys = UxideKeys.current, !key.modifierFlags.contains(.control), !keys.isShortcut(key) else {
            return false
        }
        let held = key.modifierFlags
        let sign = held.isDisjoint(with: [.command, .alternate]) ? key.characters : key.charactersIgnoringModifiers
        let name = Self.names[key.keyCode] ?? (sign.count == 1 ? sign : nil)
        guard let name else { return false }
        return keys.hear(name, ctrl: held.contains(.command), shift: held.contains(.shift), alt: held.contains(.alternate))
    }
}
