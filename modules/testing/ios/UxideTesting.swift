// For: UxideTesting
// A part of the native half of crates/uxide/src/testing.rs. Only an app built
// by `uxide test` contains it. On a Mac the app also clicks and types by itself,
// so that nobody loses the pointer and no permission is needed.
import UIKit

@objc(UxideTesting)
final class UxideTesting: NSObject {
    private struct Seen: Encodable {
        let text: String
        let label: String
        let field: Bool
        let shown: Bool
        let x: Double
        let y: Double
        let width: Double
        let height: Double
    }

    private weak var focused: UIView?
    /// What `look` has found, for `show`.
    private var views: [UIView] = []

    @objc func clear(_ call: UxideCall) {
        #if targetEnvironment(macCatalyst)
        // No files are deleted here, ever: without a sandbox these would be the documents of the
        // user. Each start of a test has a new folder instead, see `Folder` in ios.rs.
        if let id = Bundle.main.bundleIdentifier, id.hasSuffix(".uxidetest") { UserDefaults.standard.removePersistentDomain(forName: id) }
        #else
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
        let files = FileManager.default
        for folder in [FileManager.SearchPathDirectory.applicationSupportDirectory, .documentDirectory, .cachesDirectory] {
            guard let own = files.urls(for: folder, in: .userDomainMask).first else { continue }
            let place = folder == .applicationSupportDirectory ? UxideShared.folder ?? own : own
            for file in (try? files.contentsOfDirectory(at: place, includingPropertiesForKeys: nil)) ?? [] {
                try? files.removeItem(at: file)
            }
        }
        #endif
        call.reply()
    }

    @objc func ready(_ call: UxideCall) {
        #if targetEnvironment(macCatalyst)
        var (size, steady) = (CGSize.zero, 0)
        func wait() {
            let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            let now = scenes.flatMap(\.windows).first { !$0.isHidden }?.bounds.size ?? .zero
            steady = now == size && now != .zero ? steady + 1 : 0
            size = now
            if steady >= 6 { return call.reply() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { wait() }
        }
        wait()
        #else
        call.reply()
        #endif
    }

    @objc func pressCall(_ call: UxideCall) {
        // By name, since an app without calls does not have it.
        let calls = NSClassFromString("UxideRinging") as? UxidePressesCalls.Type
        call.reply(calls?.press(call.string("what")) ?? false)
    }

    @objc func look(_ call: UxideCall) {
        views = []
        var seen: [Seen] = []
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        for window in scenes.flatMap(\.windows).sorted(by: { $0.windowLevel < $1.windowLevel }) where !window.isHidden {
            // The keyboard is a window of its own.
            if NSStringFromClass(type(of: window)).contains("Keyboard") || NSStringFromClass(type(of: window)).contains("TextEffects") { continue }
            walk(window, clip: window.bounds, into: &seen)
        }
        #if targetEnvironment(macCatalyst)
        lookBeside(into: &seen)
        places = seen.map { CGPoint(x: $0.x, y: $0.y) }
        #endif
        call.reply(seen)
    }

    private func walk(_ view: UIView, clip: CGRect, into seen: inout [Seen]) {
        guard !view.isHidden, view.alpha > 0.01, let window = view.window ?? view as? UIWindow else { return }
        let frame = view.convert(view.bounds, to: window)
        let inside = view.clipsToBounds || view is UIScrollView ? clip.intersection(frame) : clip
        let field = view is UITextField || (view as? UITextView)?.isEditable == true
        let text = switch view {
        case let label as UILabel: label.text ?? label.attributedText?.string ?? ""
        case let field as UITextField: (field.text ?? "").isEmpty ? field.placeholder ?? field.attributedPlaceholder?.string ?? "" : field.text ?? ""
        case let field as UITextView: field.text ?? ""
        #if targetEnvironment(macCatalyst)
        // There UIKit draws the title of its own buttons without a label.
        case let button as UIButton where !button.subviews.contains(where: { $0 is UILabel }): button.currentTitle ?? ""
        #endif
        default: ""
        }
        let label = view.accessibilityLabel ?? (view as? UITextField)?.placeholder ?? ""
        if !text.isEmpty || !label.isEmpty || field {
            let middle = CGPoint(x: frame.midX, y: frame.midY)
            // A touch is given for the whole screen, and a window need not begin where that does.
            #if targetEnvironment(macCatalyst)
            let start = CGPoint.zero
            #else
            let start = window.frame.origin
            #endif
            views.append(view)
            seen.append(Seen(
                text: text, label: label == text ? "" : label, field: field, shown: inside.contains(middle),
                x: middle.x + start.x, y: middle.y + start.y, width: frame.width, height: frame.height
            ))
        }
        if let text = view as? UITextView, !text.isEditable { links(in: text, clip: inside, window: window, into: &seen) }
        view.subviews.forEach { walk($0, clip: inside, into: &seen) }
    }

    /// The parts of a text that can be tapped, each in the middle of its first line.
    private func links(in view: UITextView, clip: CGRect, window: UIWindow, into seen: inout [Seen]) {
        let text = view.attributedText ?? NSAttributedString()
        text.enumerateAttribute(.link, in: NSRange(location: 0, length: text.length)) { link, part, _ in
            guard link != nil, let start = view.position(from: view.beginningOfDocument, offset: part.location),
                  let end = view.position(from: start, offset: part.length), let range = view.textRange(from: start, to: end) else { return }
            let frame = view.convert(view.firstRect(for: range), to: window)
            let middle = CGPoint(x: frame.midX, y: frame.midY)
            #if targetEnvironment(macCatalyst)
            let origin = CGPoint.zero
            #else
            let origin = window.frame.origin
            #endif
            views.append(view)
            seen.append(Seen(
                text: (text.string as NSString).substring(with: part).trimmingCharacters(in: .whitespaces), label: "", field: false,
                shown: clip.contains(middle), x: middle.x + origin.x, y: middle.y + origin.y, width: frame.width, height: frame.height
            ))
        }
    }

    @objc func show(_ call: UxideCall) {
        let index = call.int("index")
        if views.indices.contains(index) {
            let view = views[index]
            var parent = view.superview
            while let next = parent {
                (next as? UIScrollView)?.scrollRectToVisible(view.convert(view.bounds, to: next).insetBy(dx: 0, dy: -40), animated: false)
                parent = next.superview
            }
        }
        call.reply()
    }

    /// Selects what is there, so that the keyboard writes over it.
    @objc func typeText(_ call: UxideCall) {
        UIApplication.shared.sendAction(#selector(UIResponder.selectAll(_:)), to: nil, from: nil, for: nil)
        #if targetEnvironment(macCatalyst)
        let fields = views.filter { ($0 is UITextField || $0 is UITextView) && $0.isFirstResponder }
        guard let field = fields.last as? UIResponder & UITextInput else { return call.fail("the field did not get the focus") }
        field.selectedTextRange = field.textRange(from: field.beginningOfDocument, to: field.endOfDocument)
        let text = call.string("text")
        if text.isEmpty { field.deleteBackward() } else { text.forEach { field.insertText(String($0)) } }
        #endif
        call.reply()
    }

    @objc func failed(_ call: UxideCall) { call.reply() }

    #if targetEnvironment(macCatalyst)
    /// Where the elements of the last `look` are.
    private var places: [CGPoint] = []
    /// The buttons of a dialog, which AppKit shows: they come after the views.
    private var answers: [(UIAlertController, UIAlertAction)] = []

    private var top: UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        var top = scenes.flatMap(\.windows).first { !$0.isHidden }?.rootViewController
        while let next = top?.presentedViewController { top = next }
        return top
    }

    /// What is on top of the window without being a part of it: sheets have a window that the
    /// scene does not name, and dialogs have no views at all.
    private func lookBeside(into seen: inout [Seen]) {
        answers = []
        let known = Set(views.compactMap(\.window))
        var above = top
        var sheets: [UIWindow] = []
        while let controller = above {
            if !(controller is UIAlertController), let window = controller.viewIfLoaded?.window, !known.contains(window), !sheets.contains(window) {
                sheets.insert(window, at: 0)
            }
            above = controller.presentingViewController
        }
        sheets.forEach { walk($0, clip: $0.bounds, into: &seen) }
        guard let dialog = top as? UIAlertController, !dialog.isBeingDismissed else { return }
        func say(_ text: String?, _ place: CGPoint) {
            guard let text, !text.isEmpty else { return }
            seen.append(Seen(text: text, label: "", field: false, shown: true, x: place.x, y: place.y, width: 0, height: 0))
        }
        for action in dialog.actions where action.title != nil {
            answers.append((dialog, action))
            say(action.title, CGPoint(x: -1, y: -Double(answers.count)))
        }
        say(dialog.title, CGPoint(x: -2, y: -1))
        say(dialog.message, CGPoint(x: -2, y: -2))
    }

    @objc func touch(_ call: UxideCall) {
        let place = CGPoint(x: call.double("x"), y: call.double("y"))
        switch call.string("what") {
        case "return":
            // Only the window in front gets the keys of a field, and this one stays behind.
            let field = views.last { ($0 is UITextField || $0 is UITextView) && $0.isFirstResponder }
            guard let line = field as? UITextField else {
                (field as? UITextView)?.insertText("\n")
                break
            }
            if line.delegate?.textFieldShouldReturn?(line) ?? true { line.sendActions(for: .editingDidEndOnExit) }
        case "back": UxideMac.press("[", code: 33, held: UxideMac.command)
        case let what:
            if place.x == -1 {
                let (dialog, action) = answers[Int(-place.y) - 1]
                // What a click on the button does. Its window belongs to AppKit.
                dialog.perform(NSSelectorFromString("_dismissWithAction:"), with: action)
                break
            }
            guard let index = places.lastIndex(of: place), views.indices.contains(index), let window = views[index].window else {
                return call.fail("there is nothing at this place any more")
            }
            whenReached(views[index], at: place, in: window) { [self] in
                if what == "tap", use(views[index], at: place) { return call.reply() }
                UxideMac.click(window, place, for: what == "press" ? 0.9 : 0.05) { call.reply() }
            }
            return
        }
        call.reply()
    }

    /// Runs `click` once nothing lies over the view any more: clicks get lost while a screen moves in, and
    /// under the picture of the start. What stays covered is clicked nevertheless, as a person would.
    private func whenReached(_ view: UIView, at place: CGPoint, in window: UIWindow, tries: Int = 40, click: @escaping () -> Void) {
        let hit = window.hitTest(place, with: nil)
        // What takes the taps of a container lies beside its texts, and so does what covers the start.
        let beside = hit?.accessibilityViewIsModal == true ? nil : hit?.superview
        let around = [hit, beside].compactMap { $0 }.filter { $0 !== window }
        let isReached = around.contains { $0.isDescendant(of: view) || view.isDescendant(of: $0) }
        let isMoving = top?.transitionCoordinator != nil
            || sequence(first: view as UIResponder, next: \.next).contains { ($0 as? UIViewController)?.transitionCoordinator != nil }
        if isReached && !isMoving || tries == 0 { return click() }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { [self] in
            whenReached(view, at: place, in: window, tries: tries - 1, click: click)
        }
    }

    /// Does what a click does, for what takes one reliably only in the window in front: this one stays
    /// behind the others. Says whether there was something of the kind, and nothing lies over it.
    private func use(_ view: UIView, at place: CGPoint) -> Bool {
        func around<V: UIView>(_ kind: V.Type) -> V? {
            var own: UIView? = view
            while let next = own, !(next is V) { own = next.superview }
            return own as? V
        }
        guard let hit = view.window?.hitTest(place, with: nil) else { return false }
        func isReached(_ own: UIView) -> Bool { hit.isDescendant(of: own) || own.isDescendant(of: hit) }
        // A text with links is no field: a click finds out what is there.
        if let field = view as? UIView & UITextInput, (field as? UITextView)?.isEditable != false {
            return isReached(field) && field.becomeFirstResponder()
        }
        if let control = around(UIControl.self) {
            guard isReached(control), control.isEnabled else { return false }
            if let toggle = control as? UISwitch {
                toggle.setOn(!toggle.isOn, animated: false)
                toggle.sendActions(for: .valueChanged)
                return true
            }
            guard control is UIButton else { return false }
            control.sendActions(for: .touchUpInside)
            return true
        }
        if let cell = around(UITableViewCell.self), let list = around(UITableView.self), let path = list.indexPath(for: cell) {
            guard isReached(cell), list.allowsSelection, let delegate = list.delegate,
                  delegate.responds(to: #selector(UITableViewDelegate.tableView(_:didSelectRowAt:))) else { return false }
            // Something in the row may take the click for itself.
            var own: UIView? = hit
            while let next = own, next !== cell {
                if next.gestureRecognizers?.contains(where: { $0 is UITapGestureRecognizer }) == true { return false }
                own = next.superview
            }
            delegate.tableView?(list, didSelectRowAt: path)
            return true
        }
        // The entries of a sidebar.
        if let cell = around(UICollectionViewCell.self), let list = around(UICollectionView.self), let path = list.indexPath(for: cell) {
            guard isReached(cell) else { return false }
            list.selectItem(at: path, animated: false, scrollPosition: [])
            list.delegate?.collectionView?(list, didSelectItemAt: path)
            return true
        }
        return false
    }

    /// Chooses in the menu of a button, without opening it: the menus of AppKit stop everything
    /// else until somebody has chosen.
    @objc func pick(_ call: UxideCall) {
        let place = CGPoint(x: call.double("x"), y: call.double("y"))
        guard let index = places.lastIndex(of: place), views.indices.contains(index) else { return call.reply(false) }
        var view: UIView? = views[index]
        while let own = view, (own as? UIButton)?.menu == nil { view = own.superview }
        guard let button = view as? UIButton, let menu = button.menu else { return call.reply(false) }
        func find(_ menu: UIMenu) -> UIAction? {
            for entry in menu.children {
                if let action = entry as? UIAction, action.title == call.string("option"), !action.attributes.contains(.disabled) { return action }
                if let inner = entry as? UIMenu, let action = find(inner) { return action }
            }
            return nil
        }
        guard let action = find(menu) else { return call.fail("the menu has no \"\(call.string("option"))\"") }
        action.performWithSender(button, target: nil)
        call.reply(true)
    }

    @objc func pressKey(_ call: UxideCall) {
        let codes: [String: (String, UInt16)] = [
            "Enter": ("\r", 36), "Tab": ("\t", 48), " ": (" ", 49), "Backspace": ("\u{7f}", 51), "Escape": ("\u{1b}", 53),
            "Delete": ("\u{f728}", 117), "Home": ("\u{f729}", 115), "End": ("\u{f72b}", 119),
            "PageUp": ("\u{f72c}", 116), "PageDown": ("\u{f72d}", 121),
            "Left": ("\u{f702}", 123), "Right": ("\u{f703}", 124), "Down": ("\u{f701}", 125), "Up": ("\u{f700}", 126),
        ]
        let key = call.string("key")
        var held: UInt = 0
        if call.bool("ctrl") { held |= UxideMac.command }
        if call.bool("shift") { held |= 1 << 17 }
        if call.bool("alt") { held |= 1 << 19 }
        let (sign, code) = codes[key] ?? (key.lowercased(), UxideMac.letters[key.lowercased()] ?? 0)
        // The menus and Escape for a sheet hear a key wherever the window is. For `on_key` it has to be in front,
        // so this one goes to where a shortcut arrives.
        let name = NSSelectorFromString("uxideShortcut:")
        if held & UxideMac.command == 0, !(key == "Escape" && top?.presentingViewController != nil),
           let app = UIApplication.shared.delegate as? NSObject, app.responds(to: name) {
            let event = [key, "", call.bool("shift") ? "1" : "", call.bool("alt") ? "1" : ""]
            app.perform(name, with: UIKeyCommand(title: "", action: name, input: sign, propertyList: event))
        } else {
            UxideMac.press(sign, code: code, held: held)
        }
        call.reply()
    }

    /// What the window shows, in Base64: the sandbox does not let the app write where the
    /// command keeps pictures.
    @objc func picture(_ call: UxideCall) {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).filter { !$0.isHidden }
        guard let first = windows.first else { return call.reply("") }
        let sheets = top?.viewIfLoaded?.window.map { windows.contains($0) ? [] : [$0] } ?? []
        let png = UIGraphicsImageRenderer(bounds: first.bounds).pngData { _ in
            for window in windows + sheets {
                let (size, space) = (window.bounds.size, first.bounds.size)
                let corner = CGPoint(x: (space.width - size.width) / 2, y: (space.height - size.height) / 2)
                window.drawHierarchy(in: CGRect(origin: corner, size: size), afterScreenUpdates: true)
            }
        }
        call.reply(png.base64EncodedString())
    }
    #else
    @objc func touch(_ call: UxideCall) { call.reply() }
    @objc func pick(_ call: UxideCall) { call.reply(false) }
    @objc func pressKey(_ call: UxideCall) { call.reply() }
    @objc func picture(_ call: UxideCall) { call.reply("") }
    #endif
}

#if targetEnvironment(macCatalyst)
extension UxideTesting: UxideStartsWithApp {
    static func appStarted() {
        UxideMac.hideWindows()
        UxideMac.ignorePointer()
    }
}

/// A pointer and a keyboard for the app's own window. UIKit cannot make events, AppKit can. It is
/// in the process of every Catalyst app, but not in its headers.
enum UxideMac {
    static let command: UInt = 1 << 20
    static let letters: [String: UInt16] = [
        "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14,
        "r": 15, "y": 16, "t": 17, "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "=": 24, "9": 25, "7": 26, "-": 27,
        "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, ";": 41, ",": 43,
        "/": 44, "n": 45, "m": 46, ".": 47,
    ]

    private static var application: NSObject { NSClassFromString("NSApplication")!.value(forKey: "sharedApplication") as! NSObject }

    /// Nobody should see the windows of a test, which would get in the way. They are transparent and
    /// behind all others, and UIKit draws into them all the same.
    static func hideWindows() {
        guard let own = NSClassFromString("NSWindow") else { return }
        let toFront: @convention(block) (NSObject, AnyObject?) -> Void = { window, _ in
            window.setValue(0.0, forKey: "alphaValue")
            window.setValue(true, forKey: "ignoresMouseEvents")
            window.perform(NSSelectorFromString("orderBack:"), with: nil)
        }
        for name in ["makeKeyAndOrderFront:", "orderFront:"] {
            guard let method = class_getInstanceMethod(own, NSSelectorFromString(name)) else { continue }
            method_setImplementation(method, imp_implementationWithBlock(toFront))
        }
        keepTransparent(own)
    }

    /// Sheets and dialogs fade in, and are not shown by the methods above.
    private static func keepTransparent(_ own: AnyClass) {
        typealias Fade = @convention(c) (NSObject, Selector, CGFloat) -> Void
        let fade = NSSelectorFromString("setAlphaValue:")
        guard let method = class_getInstanceMethod(own, fade) else { return }
        let before = unsafeBitCast(method_getImplementation(method), to: Fade.self)
        let never: @convention(block) (NSObject, CGFloat) -> Void = { window, _ in before(window, fade, 0) }
        method_setImplementation(method, imp_implementationWithBlock(never))

        typealias Order = @convention(c) (NSObject, Selector, Int, Int) -> Void
        let order = NSSelectorFromString("orderWindow:relativeTo:")
        guard let method = class_getInstanceMethod(own, order) else { return }
        let show = unsafeBitCast(method_getImplementation(method), to: Order.self)
        let hidden: @convention(block) (NSObject, Int, Int) -> Void = { window, how, other in
            before(window, fade, 0)
            show(window, order, how, other)
        }
        method_setImplementation(method, imp_implementationWithBlock(hidden))
    }

    private static var windows: [NSObject] { application.value(forKey: "windows") as? [NSObject] ?? [] }

    /// The window of AppKit around one of UIKit.
    private static func around(_ window: UIWindow) -> NSObject? {
        let name = NSSelectorFromString("uiWindows")
        let own = windows.first { $0.responds(to: name) && ($0.perform(name)?.takeUnretainedValue() as? [UIWindow])?.contains(window) == true }
        // A sheet is in a plain window, which does not say what is in it.
        return own ?? windows.last { $0.value(forKey: "isSheet") as? Bool == true }
    }

    /// In the events made here, to tell them from those of the real pointer.
    private static let own = 0x7578

    /// The app does not hear of the real pointer: when somebody moves it while a test holds something
    /// down, UIKit ends that touch where the real pointer is.
    static func ignorePointer() {
        guard let events = NSClassFromString("NSEvent") else { return }
        // Buttons down, up and dragged, moves, and in and out of an area.
        let kinds: UInt64 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 25, 26, 27].reduce(0) { $0 | 1 << $1 }
        let filter: @convention(block) (NSObject) -> NSObject? = { event in
            let type = event.value(forKey: "type") as? UInt ?? 0
            // Of an event for an area AppKit gives no such number away.
            let isOwn = type != 8 && type != 9 && event.value(forKey: "eventNumber") as? Int == own
            return isOwn ? event : nil
        }
        typealias Watch = @convention(c) (AnyClass, Selector, UInt64, AnyObject) -> AnyObject?
        let name = NSSelectorFromString("addLocalMonitorForEventsMatchingMask:handler:")
        guard let method = class_getClassMethod(events, name) else { return }
        watching = unsafeBitCast(method_getImplementation(method), to: Watch.self)(events, name, kinds, filter as AnyObject)
    }

    private static var watching: AnyObject?

    static func click(_ window: UIWindow, _ place: CGPoint, for time: Double, then done: @escaping () -> Void) {
        click(window, place, down: true)
        DispatchQueue.main.asyncAfter(deadline: .now() + time) {
            click(window, place, down: false)
            // It waits in the queue now. What the test does next, such as going back, must not overtake it.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1, execute: done)
        }
    }

    static func click(_ window: UIWindow, _ place: CGPoint, down: Bool) {
        guard let native = around(window), let content = native.value(forKey: "contentView") as? NSObject,
              let frame = (content.value(forKey: "frame") as? NSValue)?.cgRectValue, window.bounds.width > 0,
              let events = NSClassFromString("NSEvent") else { return }
        // AppKit counts from below, and an app for the iPad is drawn smaller.
        let scale = frame.width / window.bounds.width
        let point = CGPoint(x: place.x * scale, y: frame.height - place.y * scale)
        let name = NSSelectorFromString("mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:")
        typealias Make = @convention(c) (AnyClass, Selector, UInt, CGPoint, UInt, Double, Int, AnyObject?, Int, Int, Float) -> AnyObject?
        guard let method = class_getClassMethod(events, name) else { return }
        let make = unsafeBitCast(method_getImplementation(method), to: Make.self)
        let number = native.value(forKey: "windowNumber") as? Int ?? 0
        let event = make(events, name, down ? 1 : 2, point, 0, ProcessInfo.processInfo.systemUptime, number, nil, own, 1, down ? 1 : 0)
        post(event)
    }

    /// Through the queue, as from a real pointer: a button of AppKit takes the next events from there
    /// by itself while it is held down.
    private static func post(_ event: AnyObject?) {
        guard let event else { return }
        typealias Post = @convention(c) (NSObject, Selector, AnyObject, ObjCBool) -> Void
        let name = NSSelectorFromString("postEvent:atStart:")
        unsafeBitCast(application.method(for: name), to: Post.self)(application, name, event, false)
    }

    /// Presses a key by its sign and its place on the keyboard.
    static func press(_ sign: String, code: UInt16, held: UInt = 0) {
        guard let events = NSClassFromString("NSEvent") else { return }
        let name = NSSelectorFromString("keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:")
        typealias Make = @convention(c) (AnyClass, Selector, UInt, CGPoint, UInt, Double, Int, AnyObject?, NSString, NSString, ObjCBool, UInt16) -> AnyObject?
        guard let method = class_getClassMethod(events, name) else { return }
        let make = unsafeBitCast(method_getImplementation(method), to: Make.self)
        let main = windows.first { $0.value(forKey: "canBecomeMainWindow") as? Bool == true }
        let number = main?.value(forKey: "windowNumber") as? Int ?? 0
        for type: UInt in [10, 11] {
            let time = ProcessInfo.processInfo.systemUptime
            post(make(events, name, type, .zero, held, time, number, nil, sign as NSString, sign as NSString, false, code))
        }
    }
}
#endif

