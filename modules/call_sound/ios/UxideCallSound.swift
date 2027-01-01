// For: UxideCallSound
// The native half of ../mod.rs.
import AVFoundation

@objc(UxideCallSound)
final class UxideCallSound: NSObject {
    private var isSpeaker = false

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
        try? AVAudioSession.sharedInstance().overrideOutputAudioPort(isSpeaker ? .speaker : .none)
        call.reply()
    }

    @objc func stop(_ call: UxideCall) {
        let session = AVAudioSession.sharedInstance()
        try? session.overrideOutputAudioPort(.none)
        // Players of this app are heard as before, and without one the music of others goes on.
        let isHeard = (NSClassFromString("UxidePlayers") as? UxidePlaysSound.Type)?.isHeard == true
        let isHeld = Self.calls?.whenHeard {} ?? false
        if !isHeard && !isHeld { try? session.setActive(false, options: .notifyOthersOnDeactivation) }
        try? session.setCategory(.playback, mode: .default)
        call.reply()
    }
}
