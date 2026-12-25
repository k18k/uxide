// For: UxideAccessLocation
// A part of the native half of crates/uxide/src/permissions.rs.
import Foundation
import CoreLocation

@objc(UxideAccessLocation)
final class UxideAccessLocation: NSObject, CLLocationManagerDelegate {
    @objc func access(_ call: UxideCall) {
        // Without the text iOS would stop the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSLocationWhenInUseUsageDescription") != nil else {
            return call.fail("say why the app wants it, with NSLocationWhenInUseUsageDescription under [ios.info] in uxide.toml")
        }
        guard call.bool("ask"), manager.authorizationStatus == .notDetermined else { return call.reply(status) }
        waiting.append(call)
        manager.delegate = self
        manager.requestWhenInUseAuthorization()
    }

    private var status: String {
        switch manager.authorizationStatus {
        case .authorizedAlways, .authorizedWhenInUse: "granted"
        case .denied: "denied"
        case .restricted: "restricted"
        default: "notAsked"
        }
    }

    private let manager = CLLocationManager()
    private var waiting: [UxideCall] = []

    func locationManagerDidChangeAuthorization(_: CLLocationManager) {
        // It also says how things are before the user has answered.
        guard manager.authorizationStatus != .notDetermined else { return }
        waiting.forEach { $0.reply(status) }
        waiting = []
    }
}
