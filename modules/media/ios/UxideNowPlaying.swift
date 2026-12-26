// For: UxideNowPlaying
import MediaPlayer

/// What plays on the lock screen, with its buttons.
@objc(UxideNowPlaying)
final class UxideNowPlaying: NSObject {
    private weak var playback: UxidePlayback?
    private var texts: (title: String, artist: String) = ("", "")
    private var hasButtons = false

    @objc func show(_ call: UxideCall) {
        let modes = Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String] ?? []
        guard modes.contains("audio") else {
            return call.fail("add UIBackgroundModes = [\"audio\"] under [ios.info] in uxide.toml")
        }
        call.reply()
        guard let playback = UxidePlayers.all[call.int("id")] else { return }
        self.playback?.onChange = nil
        self.playback = playback
        texts = (call.string("title"), call.string("artist"))
        playback.inBackground = true
        playback.onChange = { [weak self] in self?.tell() }
        addButtons()
        tell()
    }

    private func tell() {
        let center = MPNowPlayingInfoCenter.default()
        guard let playback, playback.player.currentItem != nil else { return center.nowPlayingInfo = nil }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: texts.title,
            MPMediaItemPropertyArtist: texts.artist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: playback.player.currentTime().seconds,
            MPNowPlayingInfoPropertyPlaybackRate: playback.player.rate,
        ]
        info[MPMediaItemPropertyPlaybackDuration] = playback.duration
        center.nowPlayingInfo = info
    }

    private func add(_ command: MPRemoteCommand, _ run: @escaping (UxidePlayback, MPRemoteCommandEvent) -> Void) {
        _ = command.addTarget { [weak self] event in
            guard let playback = self?.playback else { return .noSuchContent }
            run(playback, event)
            // Seeking changes neither the state nor the length.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { self?.tell() }
            return .success
        }
    }

    private func addButtons() {
        if hasButtons { return }
        hasButtons = true
        let center = MPRemoteCommandCenter.shared()
        add(center.playCommand) { playback, _ in playback.play() }
        add(center.pauseCommand) { playback, _ in playback.pause() }
        add(center.togglePlayPauseCommand) { playback, _ in playback.isPlaying ? playback.pause() : playback.play() }
        add(center.skipForwardCommand) { playback, _ in playback.seek(playback.player.currentTime().seconds + 15) }
        add(center.skipBackwardCommand) { playback, _ in playback.seek(max(0, playback.player.currentTime().seconds - 15)) }
        add(center.changePlaybackPositionCommand) { playback, event in
            if let event = event as? MPChangePlaybackPositionCommandEvent { playback.seek(event.positionTime) }
        }
        center.skipForwardCommand.preferredIntervals = [15]
        center.skipBackwardCommand.preferredIntervals = [15]
    }
}
