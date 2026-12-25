// For: UxideLocation
import CoreLocation
import UIKit

@objc(UxideLocation)
final class UxideLocation: NSObject {
    /// The system does not keep them, so they stay here while they work.
    private var watchers: Set<Watcher> = []

    @objc func current(_ call: UxideCall) { watch(call, once: true) }
    @objc func follow(_ call: UxideCall) { watch(call, once: false) }

    private func watch(_ call: UxideCall, once: Bool) {
        // Without the text iOS asks nothing and never answers.
        guard Bundle.main.object(forInfoDictionaryKey: "NSLocationWhenInUseUsageDescription") != nil else {
            return call.fail("say why the app wants the location, with NSLocationWhenInUseUsageDescription under [ios.info] in uxide.toml")
        }
        let watcher = Watcher(call, once: once) { [weak self] in self?.watchers.remove($0) }
        watchers.insert(watcher)
        call.onCancel { watcher.stop() }
        watcher.start()
    }
}

private final class Watcher: NSObject, CLLocationManagerDelegate {
    private struct Place: Encodable {
        let latitude, longitude, accuracy: Double
        let altitude, speed, heading: Double?
        let timestamp: Double
    }

    private let call: UxideCall
    private let once: Bool
    private let done: (Watcher) -> Void
    private let manager = CLLocationManager()
    private var isAsking = false

    init(_ call: UxideCall, once: Bool, done: @escaping (Watcher) -> Void) {
        (self.call, self.once, self.done) = (call, once, done)
        super.init()
        manager.desiredAccuracy = switch call.string("accuracy") {
        case "City": kCLLocationAccuracyThreeKilometers
        case "Block": kCLLocationAccuracyHundredMeters
        default: kCLLocationAccuracyBest
        }
    }

    /// The system reports the permission as soon as there is a delegate.
    func start() { manager.delegate = self }

    func stop() {
        manager.stopUpdatingLocation()
        manager.delegate = nil
        done(self)
    }

    private func fail(_ reason: String) {
        if once { call.fail(reason) }
        stop()
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        switch manager.authorizationStatus {
        case .notDetermined:
            if !isAsking {
                isAsking = true
                manager.requestWhenInUseAuthorization()
            }
        case .denied, .restricted: fail("The app may not see the location")
        default:
            if once { manager.requestLocation() } else { manager.startUpdatingLocation() }
        }
    }

    func locationManager(_: CLLocationManager, didUpdateLocations places: [CLLocation]) {
        guard let place = places.last else { return }
        call.reply(Place(
            latitude: place.coordinate.latitude,
            longitude: place.coordinate.longitude,
            accuracy: place.horizontalAccuracy,
            altitude: place.verticalAccuracy > 0 ? place.altitude : nil,
            // Below zero means that the system does not know.
            speed: place.speed >= 0 ? place.speed : nil,
            heading: place.course >= 0 ? place.course : nil,
            timestamp: place.timestamp.timeIntervalSince1970 * 1000
        ))
        if once { stop() }
    }

    func locationManager(_: CLLocationManager, didFailWithError error: Error) {
        // Not now, but maybe soon.
        if !once, (error as? CLError)?.code == .locationUnknown { return }
        fail("The location is not known: \(error.localizedDescription)")
    }
}
