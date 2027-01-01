// For: UxideRinging
// The native half of ../mod.rs.
import AVFoundation
import CallKit
import PushKit
import UIKit

/// Calls that ring as those of the system.
@objc(UxideRinging)
final class UxideRinging: NSObject, UxideStartsWithApp, UxideHoldsCall, PKPushRegistryDelegate, CXProviderDelegate {
    private struct Ring: Codable {
        let id, name, text, link: String
        let is_video, own_sound: Bool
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
    /// Calls that the user has started in the simulator, without the system.
    private static var onlyInApp: Set<String> = []
    /// Whether the system has given the sound to a call, and who waits for that.
    private static var isHeard = false
    private static var waiting: [() -> Void] = []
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

    /// The user calls somebody.
    @objc func call(_ call: UxideCall) {
        guard let ring = try? call.decode(Asked.self).ring else { return call.fail("a call without its name") }
        call.reply()
        #if targetEnvironment(simulator)
        // It has no screen for a call, and ends each one at once. Nobody could try an app that hangs up then.
        Self.onlyInApp.insert(ring.id)
        #else
        Self.start(ring)
        #endif
    }

    private static func start(_ ring: Ring) {
        guard !calls.values.contains(where: { $0.ring.id == ring.id }) else { return }
        let uuid = UUID()
        // Like one that was answered: `CallSound` waits for the system, and hanging up ends it.
        calls[uuid] = (ring, true)
        let start = CXStartCallAction(call: uuid, handle: CXHandle(type: .generic, value: ring.name))
        start.isVideo = ring.is_video
        CXCallController().request(CXTransaction(action: start)) { problem in
            guard let problem else { return }
            NSLog("iOS does not allow the call: %@", problem.localizedDescription)
            DispatchQueue.main.async {
                if calls.removeValue(forKey: uuid) != nil { say(ring.id, "ended") }
            }
        }
    }

    @objc func connected(_ call: UxideCall) {
        let id = call.string("id")
        for (uuid, one) in Self.calls where one.ring.id == id {
            Self.provider.reportOutgoingCall(with: uuid, connectedAt: nil)
        }
        call.reply()
    }

    @objc func stop(_ call: UxideCall) {
        let id = call.string("id")
        Self.onlyInApp.remove(id)
        for (uuid, one) in Self.calls where one.ring.id == id { Self.end(uuid, .remoteEnded) }
        call.reply()
    }

    @objc func mute(_ call: UxideCall) {
        let id = call.string("id")
        #if targetEnvironment(simulator)
        let isOn = Self.onlyInApp.contains(id) || Self.calls.values.contains { $0.ring.id == id && $0.isAnswered }
        if isOn { Self.say(id, call.bool("on") ? "muted" : "unmuted") }
        #else
        for (uuid, one) in Self.calls where one.ring.id == id && one.isAnswered {
            let action = CXSetMutedCallAction(call: uuid, muted: call.bool("on"))
            CXCallController().request(CXTransaction(action: action)) { _ in }
        }
        #endif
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
        if let (uuid, _) = calls.first(where: { $0.value.ring.id == ring.id }) { return again(uuid, done) }
        let uuid = UUID()
        calls[uuid] = (ring, false)
        provider.reportNewIncomingCall(with: uuid, update: update(ring)) { problem in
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

    /// What the screens of the system show of a call.
    private static func update(_ ring: Ring) -> CXCallUpdate {
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: ring.name)
        update.localizedCallerName = ring.name
        // For a voice call iOS keeps its own screen and leaves the app behind, which is wrong if the app needs its own.
        update.hasVideo = ring.is_video || !ring.own_sound
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        return update
    }

    /// The same call once more, from a second message or from the app itself. iOS wants to hear of a call for each
    /// message, and only says that it knows this one.
    private static func again(_ uuid: UUID, _ done: @escaping () -> Void) {
        provider.reportNewIncomingCall(with: uuid, update: CXCallUpdate()) { _ in DispatchQueue.main.async(execute: done) }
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
        // A second message for the call that rings: another one that ends at once could take the first along.
        if let uuid = Self.calls.keys.first { return Self.again(uuid, completion) }
        // iOS ends an app that reports no call for such a message.
        let (uuid, update) = (UUID(), CXCallUpdate())
        update.localizedCallerName = Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
        Self.provider.reportNewIncomingCall(with: uuid, update: update) { _ in completion() }
        Self.provider.reportCall(with: uuid, endedAt: nil, reason: .failed)
    }

    // MARK: What the user says to it

    func providerDidReset(_ provider: CXProvider) {
        let held = Self.calls.values.filter { $0.isAnswered && $0.ring.own_sound }
        Self.calls = [:]
        for one in held { Self.say(one.ring.id, "ended") }
    }

    func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        guard let ring = Self.calls[action.callUUID]?.ring else { return action.fail() }
        // The system turns the sound on after this, and wants to know before what kind it is.
        try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP])
        action.fulfill()
        provider.reportCall(with: action.callUUID, updated: Self.update(ring))
        provider.reportOutgoingCall(with: action.callUUID, startedConnectingAt: nil)
    }

    func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        if !Self.answer(action.callUUID, then: action.fulfill) { action.fail() }
    }

    private static func answer(_ uuid: UUID, then fulfill: () -> Void) -> Bool {
        guard let ring = calls[uuid]?.ring else { return false }
        calls[uuid]?.isAnswered = true
        if ring.own_sound {
            // The system turns the sound on after this, and wants to know before what kind it is.
            try? AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP])
            fulfill()
            say(ring.id, "answered")
            // The phone may be locked, and then the app has no screen yet.
            UxideFirstScreen.prepare()
            UxideLinks.open(ring.link)
        } else {
            fulfill()
            // iOS brings the app to the front now, on a locked phone after the user has unlocked it.
            handOver(uuid, tries: 120)
        }
        return true
    }

    /// Opens the call in the app, once that is in front, and ends the one of the system: for as long as there is one,
    /// iOS gives the microphone and the camera to this process only, and a web view works in another.
    private static func handOver(_ uuid: UUID, tries: Int) {
        guard let ring = calls[uuid]?.ring else { return }
        guard UIApplication.shared.applicationState == .active else {
            guard tries > 0 else {
                // Nobody has unlocked the phone, and the caller should not wait for ever.
                end(uuid, .failed)
                return say(ring.id, "declined")
            }
            return DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { handOver(uuid, tries: tries - 1) }
        }
        end(uuid, .remoteEnded)
        say(ring.id, "answered")
        // The sound of the system goes first.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { UxideLinks.open(ring.link) }
    }

    func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        action.fulfill()
        #if targetEnvironment(simulator)
        // Nobody has hung up: it has no screen for a call, and ends each one a moment after it began. The app keeps
        // it, so that one can try what comes then.
        return
        #else
        // Also after "Answer", as long as the call is not in the app yet.
        guard let one = Self.calls.removeValue(forKey: action.callUUID) else { return }
        Self.say(one.ring.id, one.isAnswered && one.ring.own_sound ? "ended" : "declined")
        #endif
    }

    func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        action.fulfill()
        guard let ring = Self.calls[action.callUUID]?.ring else { return }
        Self.say(ring.id, action.isMuted ? "muted" : "unmuted")
    }

    // MARK: The sound of a call that the app carries itself

    func provider(_ provider: CXProvider, didActivate session: AVAudioSession) {
        Self.isHeard = true
        Self.goOn()
    }

    func provider(_ provider: CXProvider, didDeactivate session: AVAudioSession) { Self.isHeard = false }

    static func whenHeard(_ run: @escaping () -> Void) -> Bool {
        guard calls.values.contains(where: { $0.isAnswered && $0.ring.own_sound }) else { return false }
        if isHeard {
            run()
        } else {
            waiting.append(run)
            // The simulator never says it.
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) { goOn() }
        }
        return true
    }

    private static func goOn() {
        let all = waiting
        waiting = []
        for run in all { run() }
    }
}

#if targetEnvironment(simulator)
/// For `uxide test`. CallKit has no screen for a call here, so it does not hear of what the test does.
extension UxideRinging: UxidePressesCalls {
    static func press(_ what: String) -> Bool {
        if what == "answer" {
            guard let uuid = calls.first(where: { !$0.value.isAnswered })?.key else { return false }
            isHeard = true
            return answer(uuid) {}
        }
        if let id = onlyInApp.first {
            if what == "end" { onlyInApp.remove(id) }
            say(id, what == "end" ? "ended" : what)
            return true
        }
        guard let (uuid, one) = calls.first else { return false }
        if what == "end" {
            end(uuid, .remoteEnded)
            say(one.ring.id, one.isAnswered && one.ring.own_sound ? "ended" : "declined")
            return true
        }
        if one.isAnswered { say(one.ring.id, what) }
        return one.isAnswered
    }
}
#endif
