// For: UxideSignIn
import AuthenticationServices
import CryptoKit

@objc(UxideSignIn)
final class UxideSignIn: NSObject, ASWebAuthenticationPresentationContextProviding {
    private struct Answer: Encodable { let url, redirect, state, verifier: String }

    /// The system does not keep it.
    private var session: ASWebAuthenticationSession?
    private weak var anchor: UIWindow?

    @objc func open(_ call: UxideCall) {
        let redirect = call.string("redirect")
        guard let target = URL(string: redirect), let scheme = target.scheme else {
            return call.fail("say where the provider sends the user back to, such as `.redirect(\"notes://signed-in\")`")
        }
        let (state, verifier) = (random(), random())
        let challenge = encode(Data(SHA256.hash(data: Data(verifier.utf8))))
        let more = call.bool("plain") ? "" : "&redirect_uri=\(escape(redirect))&state=\(state)&code_challenge=\(challenge)&code_challenge_method=S256"
        guard let url = URL(string: call.string("url") + more) else { return call.fail("not an address: \(call.string("url"))") }
        // A domain of the app, or a scheme, which needs no entry anywhere.
        let callback: ASWebAuthenticationSession.Callback = scheme == "https"
            ? .https(host: target.host() ?? "", path: target.path()) : .customScheme(scheme)
        session?.cancel()
        let session = ASWebAuthenticationSession(url: url, callback: callback) { [weak self] found, error in
            self?.session = nil
            if let found {
                call.reply(Answer(url: found.absoluteString, redirect: redirect, state: state, verifier: verifier))
            } else if (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin {
                call.reply(Answer?.none)
            } else {
                call.fail(error?.localizedDescription ?? "The page could not be opened")
            }
        }
        session.prefersEphemeralWebBrowserSession = call.bool("fresh")
        session.presentationContextProvider = self
        anchor = call.controller?.view.window
        self.session = session
        if !session.start() {
            self.session = nil
            call.fail("The page could not be opened")
        }
    }

    func presentationAnchor(for _: ASWebAuthenticationSession) -> ASPresentationAnchor { anchor ?? ASPresentationAnchor() }

    private func random() -> String {
        encode(SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) })
    }

    /// Base64 that fits into an address.
    private func encode(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    private func escape(_ text: String) -> String {
        var plain = CharacterSet.alphanumerics
        plain.insert(charactersIn: "-._~")
        return text.addingPercentEncoding(withAllowedCharacters: plain) ?? text
    }
}
