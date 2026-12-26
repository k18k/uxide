// For: UxideRecorder
import AVFoundation

@objc(UxideRecorder)
final class UxideRecorder: NSObject {
    private struct Picked: Encodable { let url, name, mime: String; let size: Int }

    private var recorder: AVAudioRecorder?
    private var isAsking = false

    @objc func start(_ call: UxideCall) {
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
            return call.fail("add NSMicrophoneUsageDescription under [ios.info] in uxide.toml")
        }
        guard recorder == nil, !isAsking else { return call.fail("A recording is running already") }
        isAsking = true
        AVAudioApplication.requestRecordPermission { granted in
            DispatchQueue.main.async {
                self.isAsking = false
                if granted { self.begin(call) } else { call.fail("The app may not use the microphone") }
            }
        }
    }

    private func begin(_ call: UxideCall) {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".m4a")
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playAndRecord, options: [.defaultToSpeaker, .allowBluetoothHFP])
            try session.setActive(true)
            let recorder = try AVAudioRecorder(url: file, settings: [
                AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 44100, AVNumberOfChannelsKey: 1,
                AVEncoderAudioQualityKey: AVAudioQuality.high.rawValue,
            ])
            guard recorder.record() else { return call.fail("The microphone does not answer") }
            self.recorder = recorder
            call.reply()
        } catch {
            call.fail(error.localizedDescription)
        }
    }

    @objc func stop(_ call: UxideCall) {
        guard let recorder else { return call.fail("Nothing is being recorded") }
        self.recorder = nil
        recorder.stop()
        // Players of this app are heard as before, and without one the music of others goes on.
        let isHeard = (NSClassFromString("UxidePlayers") as? UxidePlaysSound.Type)?.isHeard == true
        if !isHeard { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
        try? AVAudioSession.sharedInstance().setCategory(.playback)
        guard call.bool("keep") else {
            recorder.deleteRecording()
            return call.reply(Picked?.none)
        }
        let size = (try? recorder.url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
        call.reply(Picked(url: recorder.url.absoluteString, name: "recording.m4a", mime: "audio/mp4", size: size))
    }
}
