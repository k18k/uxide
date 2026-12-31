// For: UxideRinging
// The native half of ../mod.rs.
import AVFoundation
import CallKit
import PushKit
import UIKit

/// Calls that ring as those of the system.
@objc(UxideRinging)
final class UxideRinging: NSObject, UxideStartsWithApp, PKPushRegistryDelegate, CXProviderDelegate {
    private struct Ring: Codable {
        let id, name, text, link: String
        let is_video: Bool
        let seconds: Int
    }

    private struct Asked: Decodable { let ring: Ring }

    private struct Token: Encodable {
        let service: String
        let token: String
    }

    /// Lives as long as the app.
    private static let shared = UxideRinging()
    private static let registry = PKPushRegistry(queue: .main)
    private static let provider: CXProvider = {
        let configuration = CXProviderConfiguration()
        configuration.supportsVideo = true
        configuration.maximumCallGroups = 1
        configuration.maximumCallsPerCallGroup = 1
        configuration.supportedHandleTypes = [.generic]
        return CXProvider(configuration: configuration)
    }()
    /// The calls that the system knows of.
    private static var calls: [UUID: (ring: Ring, isAnswered: Bool)] = [:]
    private static var token: String?
    private static var listeners: [UxideCall] = []

    static func appStarted() {
        provider.setDelegate(shared, queue: .main)
        registry.delegate = shared
        registry.desiredPushTypes = [.voIP]
    }

    // MARK: Called from Rust

    @objc func ring(_ call: UxideCall) {
        guard let ring = try? call.decode(Asked.self).ring else { return call.fail("a call without its name") }
        Self.begin(ring) {}
        call.reply()
    }

    @objc func stop(_ call: UxideCall) {
        let id = call.string("id")
        for (uuid, one) in Self.calls where one.ring.id == id { Self.end(uuid, .remoteEnded) }
        call.reply()
    }

    @objc func tokens(_ call: UxideCall) {
        Self.listeners.append(call)
        call.onCancel { Self.listeners.removeAll { $0 === call } }
        if let token = Self.token { call.reply(Self.written(token)) }
    }

    private static func written(_ token: String) -> Token {
        Token(service: isSandbox ? "apns-sandbox" : "apns", token: token)
    }

    /// As in UxidePush.swift: what Xcode has installed carries its profile.
    private static let isSandbox: Bool = {
        #if targetEnvironment(simulator)
        return true
        #else
        guard let path = Bundle.main.path(forResource: "embedded", ofType: "mobileprovision"),
              let profile = FileManager.default.contents(atPath: path) else { return false }
        let entry = "<key>aps-environment</key>\\s*<string>development</string>"
        return String(decoding: profile, as: UTF8.self).range(of: entry, options: .regularExpression) != nil
        #endif
    }()

    // MARK: A call of the system

    private static func begin(_ ring: Ring, done: @escaping () -> Void) {
        if calls.values.contains(where: { $0.ring.id == ring.id }) { return done() }
        let uuid = UUID()
        calls[uuid] = (ring, false)
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: ring.name)
        update.localizedCallerName = ring.name
        update.hasVideo = ring.is_video
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        provider.reportNewIncomingCall(with: uuid, update: update) { problem in
            DispatchQueue.main.async {
                // Do Not Disturb, or a blocked caller.
                if problem != nil { calls[uuid] = nil }
                done()
            }
        }
        say(ring.id, "rings")
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(ring.seconds)) {
            if calls[uuid]?.isAnswered == false { end(uuid, .unanswered) }
        }
    }

    private static func end(_ uuid: UUID, _ why: CXCallEndedReason) {
        guard calls.removeValue(forKey: uuid) != nil else { return }
        provider.reportCall(with: uuid, endedAt: nil, reason: why)
    }

    private static func say(_ id: String, _ what: String, done: @escaping () -> Void = {}) {
        // iOS lets the app work for a moment, also when nobody sees it.
        let work = UIApplication.shared.beginBackgroundTask()
        UxideShared.wake("call", ["id": id, "what": what]) { _ in
            done()
            UIApplication.shared.endBackgroundTask(work)
        }
    }

    // MARK: PushKit

    func pushRegistry(_ registry: PKPushRegistry, didUpdate credentials: PKPushCredentials, for type: PKPushType) {
        let token = credentials.token.map { String(format: "%02x", $0) }.joined()
        Self.token = token
        for call in Self.listeners { call.reply(Self.written(token)) }
    }

    func pushRegistry(
        _ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload, for type: PKPushType,
        completion: @escaping () -> Void
    ) {
        // The message only says that there is something: who calls was kept on the phone, and no server knows it.
        if let json = UxideShared.notes?.data(forKey: "uxide.ring"), let ring = try? JSONDecoder().decode(Ring.self, from: json) {
            UxideShared.notes?.removeObject(forKey: "uxide.ring")
            return Self.begin(ring, done: completion)
        }
        // iOS ends an app that reports no call for such a message.
        let (uuid, update) = (UUID(), CXCallUpdate())
        update.localizedCallerName = Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
        Self.provider.reportNewIncomingCall(with: uuid, update: update) { _ in completion() }
        Self.provider.reportCall(with: uuid, endedAt: nil, reason: .failed)
    }

    // MARK: What the user says to it

    func providerDidReset(_ provider: CXProvider) { Self.calls = [:] }

    func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        guard let ring = Self.calls[action.callUUID]?.ring else { return action.fail() }
        Self.calls[action.callUUID]?.isAnswered = true
        // The system turns the sound on after this, with what is set here.
        let mode: AVAudioSession.Mode = ring.is_video ? .videoChat : .voiceChat
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: mode, options: [.allowBluetoothHFP])
        action.fulfill()
        UxideLinks.open(ring.link)
        Self.say(ring.id, "answered")
    }

    func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        action.fulfill()
        guard let (ring, isAnswered) = Self.calls.removeValue(forKey: action.callUUID) else { return }
        Self.say(ring.id, isAnswered ? "ended" : "declined")
    }
}
