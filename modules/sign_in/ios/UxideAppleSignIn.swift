// For: UxideAppleSignIn
import AuthenticationServices

@objc(UxideAppleSignIn)
final class UxideAppleSignIn: NSObject, ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding {
    private struct User: Encodable { let user, identityToken, code: String; let email, name: String? }

    private var call: UxideCall?
    private var controller: ASAuthorizationController?

    @objc func ask(_ call: UxideCall) {
        self.call?.reply(User?.none)
        self.call = call
        let request = ASAuthorizationAppleIDProvider().createRequest()
        request.requestedScopes = [.fullName, .email]
        request.nonce = call.string("nonce")
        let controller = ASAuthorizationController(authorizationRequests: [request])
        controller.delegate = self
        controller.presentationContextProvider = self
        self.controller = controller
        controller.performRequests()
    }

    func presentationAnchor(for _: ASAuthorizationController) -> ASPresentationAnchor {
        call?.controller?.view.window ?? ASPresentationAnchor()
    }

    func authorizationController(
        controller _: ASAuthorizationController, didCompleteWithAuthorization authorization: ASAuthorization
    ) {
        defer { done() }
        guard let found = authorization.credential as? ASAuthorizationAppleIDCredential else { call?.reply(User?.none); return }
        let text = { (data: Data?) in data.map { String(decoding: $0, as: UTF8.self) } ?? "" }
        let name = found.fullName.map { PersonNameComponentsFormatter.localizedString(from: $0, style: .default) }
        call?.reply(User?.some(User(
            user: found.user, identityToken: text(found.identityToken), code: text(found.authorizationCode),
            email: found.email, name: name
        )))
    }

    func authorizationController(controller _: ASAuthorizationController, didCompleteWithError error: Error) {
        defer { done() }
        switch (error as? ASAuthorizationError)?.code {
        case .canceled: call?.reply(User?.none)
        // Without the entitlement iOS says only this.
        case .unknown: call?.fail(
            "\(error.localizedDescription) Is \"com.apple.developer.applesignin\" under [ios.entitlements] in uxide.toml, and an Apple account on this device?"
        )
        default: call?.fail(error.localizedDescription)
        }
    }

    private func done() { (call, controller) = (nil, nil) }
}
