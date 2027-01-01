import SwiftUI
import UIKit

/// Hosts the UIKit screens that the Rust app builds.
struct RustView: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> HostController {
        HostController()
    }

    func updateUIViewController(_ controller: HostController, context: Context) {}
}

/// Shows the Rust app's root controller.
///
/// Normally the app is linked into this binary and started once. With hot
/// reload (`uxide run ios --hot`), the environment variable
/// `UXIDE_HOT` names a file that holds the path of the app's current
/// dynamic library. This controller loads that library, and loads the next
/// one whenever the file changes: the new code replaces the screens while the
/// Rust framework, which stays loaded, carries the state over.
final class HostController: UIViewController {
    private var shown: UIViewController?
    private var hotFile: String?
    private var loadedLibrary = ""
    private var timer: Timer?

    override func viewDidLoad() {
        super.viewDidLoad()
        if let file = ProcessInfo.processInfo.environment["UXIDE_HOT"] {
            hotFile = file
            loadIfChanged()
            timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in
                self?.loadIfChanged()
            }
        } else {
            show(UxideFirstScreen.take())
        }
    }

    /// Loads the library named in the hot file, if it is a new one.
    private func loadIfChanged() {
        guard let hotFile,
              let contents = try? String(contentsOfFile: hotFile, encoding: .utf8)
        else { return }
        let library = contents.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !library.isEmpty, library != loadedLibrary else { return }
        loadedLibrary = library

        // Older libraries stay loaded on purpose: values they created may live on.
        guard let handle = dlopen(library, RTLD_NOW) else {
            showMessage("Could not load the new code:\n\(String(cString: dlerror()))")
            return
        }
        guard let symbol = dlsym(handle, "uxide_main") else {
            showMessage("The new code has no `uxide_main`. Is `#[uxide::main]` missing?")
            return
        }
        typealias Main = @convention(c) () -> UnsafeMutableRawPointer?
        show(unsafeBitCast(symbol, to: Main.self)())
    }

    private func show(_ pointer: UnsafeMutableRawPointer?) {
        guard let pointer else {
            showMessage("The Rust app did not start")
            return
        }
        // Rust hands the controller over with a +1 retain count.
        let next = Unmanaged<UIViewController>.fromOpaque(pointer).takeRetainedValue()
        // Stay on the tab the developer was looking at.
        if let previous = shown as? UITabBarController, let tabs = next as? UITabBarController,
           previous.selectedIndex < (tabs.viewControllers?.count ?? 0) {
            tabs.selectedIndex = previous.selectedIndex
        }
        replaceShown(with: next)
    }

    private func showMessage(_ message: String) {
        let controller = UIViewController()
        let label = UILabel()
        label.text = message
        label.numberOfLines = 0
        label.textAlignment = .center
        controller.view = label
        controller.view.backgroundColor = .systemBackground
        replaceShown(with: controller)
    }

    private func replaceShown(with next: UIViewController) {
        if let shown {
            shown.willMove(toParent: nil)
            shown.view.removeFromSuperview()
            shown.removeFromParent()
        }
        addChild(next)
        next.view.frame = view.bounds
        next.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(next.view)
        next.didMove(toParent: self)
        shown = next
        (NSClassFromString("UxideSplash") as? UxideCoversStart.Type)?.cover(view)
        UxideLinks.start()
    }
}
