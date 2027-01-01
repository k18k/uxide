// For: UxideWebView
// The native half of ../mod.rs.
import UIKit
import WebKit

/// Shows a page, and talks with it.
@objc(UxideWebView)
final class UxideWebView: UIView, WKNavigationDelegate, WKUIDelegate {
    private struct Wanted: Decodable, Equatable {
        let source: String?
        let html: String?
        let before: String?
        let media: Bool
        let talks: Bool
        let asks: Bool
    }

    private enum Event: Encodable {
        case error(String), message(String), navigate(id: Int, url: String)

        private enum Key: String, CodingKey { case error, message, navigate, id, url }

        func encode(to encoder: Encoder) throws {
            var event = encoder.container(keyedBy: Key.self)
            switch self {
            case .error(let reason): try event.encode(reason, forKey: .error)
            case .message(let text): try event.encode(text, forKey: .message)
            case .navigate(let id, let url):
                var place = event.nestedContainer(keyedBy: Key.self, forKey: .navigate)
                try place.encode(id, forKey: .id)
                try place.encode(url, forKey: .url)
            }
        }
    }

    /// The page would keep the view alive that listens to it.
    private final class Listener: NSObject, WKScriptMessageHandler {
        weak var view: UxideWebView?

        func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.frameInfo.isMainFrame, let text = message.body as? String else { return }
            view?.report(.message(text))
        }
    }

    @objc var onEvent: ((String) -> Void)?
    @objc var data: String = "" { didSet { show() } }

    fileprivate private(set) var web: WKWebView?
    private var wanted: Wanted?
    /// Whether the next change of the address comes from the app.
    private var isOwnLoad = false
    private var questions: [Int: (WKNavigationActionPolicy) -> Void] = [:]
    private var asked = 0

    override func layoutSubviews() {
        super.layoutSubviews()
        web?.frame = bounds
    }

    private func show() {
        guard let next = try? JSONDecoder().decode(Wanted.self, from: Data(data.utf8)), next != wanted else { return }
        wanted = next
        let web = self.web ?? create(next)
        isOwnLoad = true
        if let html = next.html {
            // A secure address: without one a page may not use the camera.
            web.loadHTMLString(html, baseURL: URL(string: "https://app.localhost/"))
        } else if let url = next.source.flatMap({ URL(string: $0) }) {
            if url.isFileURL {
                web.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
            } else {
                web.load(URLRequest(url: url))
            }
        }
    }

    private func create(_ wanted: Wanted) -> WKWebView {
        let settings = WKWebViewConfiguration()
        settings.allowsInlineMediaPlayback = true
        if wanted.media { settings.mediaTypesRequiringUserActionForPlayback = [] }
        if wanted.talks {
            let listener = Listener()
            listener.view = self
            settings.userContentController.add(listener, name: "uxide")
            settings.userContentController.addUserScript(WKUserScript(
                source: "window.uxide = { post(text) { webkit.messageHandlers.uxide.postMessage(String(text)); } };",
                injectionTime: .atDocumentStart, forMainFrameOnly: true
            ))
        }
        if let before = wanted.before {
            settings.userContentController.addUserScript(WKUserScript(
                source: before, injectionTime: .atDocumentStart, forMainFrameOnly: true
            ))
        }
        if wanted.html != nil {
            // Without this WebKit shows a page as if the phone was a computer.
            settings.userContentController.addUserScript(WKUserScript(
                source: """
                if (!document.querySelector("meta[name=viewport]")) {
                  const meta = document.createElement("meta");
                  meta.name = "viewport";
                  meta.content = "width=device-width, initial-scale=1";
                  document.head.append(meta);
                }
                """,
                injectionTime: .atDocumentEnd, forMainFrameOnly: true
            ))
        }
        let web = WKWebView(frame: bounds, configuration: settings)
        web.navigationDelegate = self
        web.uiDelegate = self
        web.allowsBackForwardNavigationGestures = true
        // Until a page has a color of its own, the app shows.
        web.isOpaque = false
        web.backgroundColor = .clear
        #if DEBUG
        web.isInspectable = true
        #endif
        addSubview(web)
        self.web = web
        return web
    }

    private func report(_ event: Event) {
        guard let json = try? JSONEncoder().encode(event) else { return }
        onEvent?(String(decoding: json, as: UTF8.self))
    }

    fileprivate func decide(_ id: Int, go: Bool) {
        questions.removeValue(forKey: id)?(go ? .allow : .cancel)
    }

    func webView(
        _ web: WKWebView, decidePolicyFor action: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        guard let url = action.request.url, action.targetFrame?.isMainFrame ?? true else { return decisionHandler(.allow) }
        if isOwnLoad {
            isOwnLoad = false
            return decisionHandler(.allow)
        }
        // A link to another place on the same page.
        let page = { (url: URL?) in url?.absoluteString.split(separator: "#", maxSplits: 1).first }
        if url.fragment != nil && page(url) == page(web.url) { return decisionHandler(.allow) }
        if wanted?.asks == true {
            asked += 1
            questions[asked] = decisionHandler
            return report(.navigate(id: asked, url: url.absoluteString))
        }
        // Mail, telephone and other apps.
        if !["http", "https", "file", "about", "data", "blob"].contains(url.scheme ?? "") {
            UIApplication.shared.open(url)
            return decisionHandler(.cancel)
        }
        decisionHandler(.allow)
    }

    /// A link for a new window opens here.
    func webView(
        _ web: WKWebView, createWebViewWith _: WKWebViewConfiguration, for action: WKNavigationAction,
        windowFeatures _: WKWindowFeatures
    ) -> WKWebView? {
        web.load(action.request)
        return nil
    }

    func webView(_: WKWebView, didFinish _: WKNavigation!) { onEvent?("\"load\"") }
    func webView(_: WKWebView, didFail _: WKNavigation!, withError error: Error) { failed(error) }
    func webView(_: WKWebView, didFailProvisionalNavigation _: WKNavigation!, withError error: Error) { failed(error) }

    private func failed(_ error: Error) {
        let error = error as NSError
        // Another page was wanted before this one was there, or the app said no.
        let isStopped = error.code == NSURLErrorCancelled || error.domain == "WebKitErrorDomain" && error.code == 102
        if !isStopped { report(.error(error.localizedDescription)) }
    }

    func webView(
        _: WKWebView, requestMediaCapturePermissionFor _: WKSecurityOrigin, initiatedByFrame _: WKFrameInfo,
        type _: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
    ) {
        // iOS still asks for the app itself, once.
        decisionHandler(wanted?.media == true ? .grant : .deny)
    }

    func webView(
        _: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame _: WKFrameInfo,
        completionHandler: @escaping () -> Void
    ) {
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "OK", style: .default) { _ in completionHandler() })
        present(alert, or: completionHandler)
    }

    func webView(
        _: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame _: WKFrameInfo,
        completionHandler: @escaping (Bool) -> Void
    ) {
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        let cancel = Bundle(for: UIApplication.self).localizedString(forKey: "Cancel", value: "Cancel", table: nil)
        alert.addAction(UIAlertAction(title: cancel, style: .cancel) { _ in completionHandler(false) })
        alert.addAction(UIAlertAction(title: "OK", style: .default) { _ in completionHandler(true) })
        present(alert, or: { completionHandler(false) })
    }

    private func present(_ alert: UIAlertController, or skip: () -> Void) {
        var top = window?.rootViewController
        while let presented = top?.presentedViewController { top = presented }
        // WebKit stops the app when a question is never answered.
        if let top { top.present(alert, animated: true) } else { skip() }
    }
}

/// What a `WebPage` does.
@objc(UxideWebViews)
final class UxideWebViews: NSObject {
    private func page(_ call: UxideCall) -> UxideWebView? { call.view("view") as? UxideWebView }

    @objc func run(_ call: UxideCall) {
        page(call)?.web?.evaluateJavaScript(call.string("script"))
        call.reply()
    }

    @objc func post(_ call: UxideCall) {
        let text = String(decoding: (try? JSONEncoder().encode(call.string("text"))) ?? Data(), as: UTF8.self)
        page(call)?.web?.evaluateJavaScript("window.dispatchEvent(new CustomEvent('uxide', { detail: \(text) }))")
        call.reply()
    }

    @objc func back(_ call: UxideCall) {
        page(call)?.web?.goBack()
        call.reply()
    }

    @objc func reload(_ call: UxideCall) {
        page(call)?.web?.reload()
        call.reply()
    }

    @objc func decide(_ call: UxideCall) {
        page(call)?.decide(call.int("id"), go: call.bool("go"))
        call.reply()
    }
}
