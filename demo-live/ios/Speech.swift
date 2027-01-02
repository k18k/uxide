import AVFoundation

@objc(Speech) final class Speech: NSObject {
    let voice = AVSpeechSynthesizer()

    @objc func say(_ call: UxideCall) {
        let text = call.string("text")
        voice.speak(
            AVSpeechUtterance(string: text))
        call.reply(true)
    }
}
