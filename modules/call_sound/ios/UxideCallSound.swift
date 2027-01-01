// For: UxideCallSound
// The native half of ../mod.rs.
import AVFoundation
import UIKit

@objc(UxideCallSound)
final class UxideCallSound: NSObject {
    private struct Output: Encodable {
        let id, kind, name: String
    }

    private struct Outputs: Encodable {
        let all: [Output]
        let now: String
    }

    private var isSpeaker = false
    private var listeners: [UxideCall] = []

    override init() {
        super.init()
        // Also when something is connected or taken away, and when somebody chooses in the Control Center.
        NotificationCenter.default.addObserver(
            self, selector: #selector(changed), name: AVAudioSession.routeChangeNotification, object: nil)
    }

    @objc func start(_ call: UxideCall) {
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
            return call.fail("add NSMicrophoneUsageDescription under [ios.info] in uxide.toml")
        }
        AVAudioApplication.requestRecordPermission { granted in
            DispatchQueue.main.async {
                guard granted else { return call.fail("The app may not use the microphone") }
                // The system turns on the sound of a call that it knows of.
                let isHeld = Self.calls?.whenHeard { self.begin(call) } ?? false
                if !isHeld { self.begin(call) }
            }
        }
    }

    private static var calls: UxideHoldsCall.Type? { NSClassFromString("UxideRinging") as? UxideHoldsCall.Type }

    private func begin(_ call: UxideCall) {
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP])
            try session.setPreferredSampleRate(48_000)
            try session.setActive(true)
            isSpeaker = false
            call.reply(String?.none)
        } catch {
            call.fail(error.localizedDescription)
        }
    }

    @objc func speaker(_ call: UxideCall) {
        isSpeaker = call.bool("on")
        let session = AVAudioSession.sharedInstance()
        try? session.setPreferredInput(nil)
        try? session.overrideOutputAudioPort(isSpeaker ? .speaker : .none)
        call.reply()
    }

    @objc func choose(_ call: UxideCall) {
        let (session, id) = (AVAudioSession.sharedInstance(), call.string("id"))
        if id == "speaker" {
            try? session.overrideOutputAudioPort(.speaker)
        } else if let input = session.availableInputs?.first(where: { Self.output($0).id == id }) {
            // For a call iOS sends the sound to where the microphone is.
            try? session.overrideOutputAudioPort(.none)
            try? session.setPreferredInput(input)
        }
        isSpeaker = id == "speaker"
        call.reply()
    }

    @objc func outputs(_ call: UxideCall) {
        listeners.append(call)
        call.onCancel { [weak self] in DispatchQueue.main.async { self?.listeners.removeAll { $0 === call } } }
        call.reply(Self.known())
    }

    @objc private func changed() {
        DispatchQueue.main.async {
            let known = Self.known()
            for call in self.listeners { call.reply(known) }
        }
    }

    private static func known() -> Outputs {
        let session = AVAudioSession.sharedInstance()
        let now = session.currentRoute.outputs.first.map(output)
        var all = (session.availableInputs ?? []).map(output)
        // Headphones without a microphone are only in the route, and nobody can choose the ear beside them.
        if let now, now.kind == "Wired", !all.contains(where: { $0.id == now.id }) { all.append(now) }
        // An iPad has no place for the ear: there its own microphone goes with the loudspeaker.
        if UIDevice.current.userInterfaceIdiom != .phone || all.contains(where: { $0.kind == "Wired" }) {
            all.removeAll { $0.kind == "Ear" }
        }
        all.append(Output(id: "speaker", kind: "Speaker", name: ""))
        return Outputs(all: all, now: now?.id ?? "")
    }

    /// The same for the two halves of a device, its microphone and what it is heard with.
    private static func output(_ port: AVAudioSessionPortDescription) -> Output {
        switch port.portType {
        case .builtInMic, .builtInReceiver: return Output(id: "ear", kind: "Ear", name: "")
        case .builtInSpeaker: return Output(id: "speaker", kind: "Speaker", name: "")
        case .headsetMic, .headphones, .usbAudio, .lineIn, .lineOut: return Output(id: "wired", kind: "Wired", name: port.portName)
        case .carAudio: return Output(id: "car", kind: "Car", name: port.portName)
        default:
            // "00:11:22:33:44:55-tsco" and "00:11:22:33:44:55-tacl" are one device.
            let id = port.uid.split(separator: "-").first.map(String.init) ?? port.uid
            return Output(id: id, kind: "Bluetooth", name: port.portName)
        }
    }

    @objc func stop(_ call: UxideCall) {
        let session = AVAudioSession.sharedInstance()
        try? session.overrideOutputAudioPort(.none)
        try? session.setPreferredInput(nil)
        // Players of this app are heard as before, and without one the music of others goes on.
        let isHeard = (NSClassFromString("UxidePlayers") as? UxidePlaysSound.Type)?.isHeard == true
        let isHeld = Self.calls?.whenHeard {} ?? false
        if !isHeard && !isHeld { try? session.setActive(false, options: .notifyOthersOnDeactivation) }
        try? session.setCategory(.playback, mode: .default)
        call.reply()
    }
}
