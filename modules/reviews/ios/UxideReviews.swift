// For: UxideReviews
import StoreKit
import UIKit

@objc(UxideReviews)
final class UxideReviews: NSObject {
    @objc func ask(_ call: UxideCall) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let scene = scenes.first(where: { $0.activationState == .foregroundActive }) ?? scenes.first {
            Task { @MainActor in AppStore.requestReview(in: scene) }
        }
        call.reply()
    }
}
