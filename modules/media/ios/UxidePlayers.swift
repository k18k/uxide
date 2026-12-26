// For: UxidePlayers
// The native half of ../mod.rs.
import AVKit

/// One film or sound that plays.
final class UxidePlayback: NSObject {
    private struct Report: Encodable, Equatable { let state: String; let position: Double; let duration: Double? }
    private struct Failure: Encodable { let error: String }

    let player: AVPlayer
    private let call: UxideCall
    private var observers: [NSKeyValueObservation] = []
    private var clock: Any?
    private var last: Report?
    private var hasEnded = false
    private var repeats = false
    /// Whether it goes on when the user leaves the app.
    var inBackground = false
    /// Whether the film is in the small window over other apps.
    var isInPicture = false
    /// For the lock screen.
    var onChange: (() -> Void)?
    /// What listens to the buttons there, `next` and `previous`.
    var buttons: [String: [UxideCall]] = [:]

    init(_ url: URL, _ call: UxideCall) {
        self.call = call
        let item = AVPlayerItem(url: url)
        // Voices keep their height at another speed.
        item.audioTimePitchAlgorithm = .timeDomain
        player = AVPlayer(playerItem: item)
        super.init()
        let changed: () -> Void = { [weak self] in DispatchQueue.main.async { self?.report() } }
        observers = [
            player.observe(\.timeControlStatus) { _, _ in changed() },
            item.observe(\.status) { _, _ in changed() },
        ]
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 4), queue: .main) { _ in changed() }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(atEnd), name: AVPlayerItem.didPlayToEndTimeNotification, object: item)
        center.addObserver(self, selector: #selector(left), name: UIApplication.didEnterBackgroundNotification, object: nil)
    }

    func stop() {
        player.pause()
        if let clock { player.removeTimeObserver(clock) }
        (clock, observers) = (nil, [])
        NotificationCenter.default.removeObserver(self)
        player.replaceCurrentItem(with: nil)
        onChange?()
        onChange = nil
    }

    var isPlaying: Bool { player.timeControlStatus != .paused }

    var duration: Double? { player.currentItem.map(\.duration.seconds).flatMap { $0.isFinite && $0 > 0 ? $0 : nil } }

    func play() {
        if player.volume > 0 {
            // Heard also when the switch at the side is off, as music and films are.
            UxidePlayers.use(.playback)
            try? AVAudioSession.sharedInstance().setActive(true)
        }
        if hasEnded { player.seek(to: .zero) }
        hasEnded = false
        player.play()
        report()
    }

    func pause() { player.pause() }

    func seek(_ seconds: Double) {
        hasEnded = false
        let place = CMTime(seconds: min(seconds, duration ?? seconds), preferredTimescale: 600)
        player.seek(to: place, toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in self?.report() }
    }

    func act(_ what: String, _ value: Double) {
        switch what {
        case "play": play()
        case "pause": pause()
        case "seek": seek(value)
        case "volume": player.volume = Float(value)
        case "repeat": repeats = value > 0
        case "rate":
            player.defaultRate = Float(value)
            if isPlaying { player.rate = Float(value) }
        default: break
        }
    }

    @objc private func atEnd() {
        if repeats {
            player.seek(to: .zero)
            player.play()
        } else {
            hasEnded = true
            report()
        }
    }

    @objc private func left() {
        if !inBackground && !isInPicture { pause() }
    }

    private func report() {
        guard let item = player.currentItem else { return }
        if let error = item.error {
            if last?.state != "failed" { call.reply(Failure(error: error.localizedDescription)) }
            last = Report(state: "failed", position: 0, duration: nil)
            return
        }
        let state = if hasEnded { "ended" } else if player.timeControlStatus == .playing { "playing" }
            else if player.timeControlStatus == .waitingToPlayAtSpecifiedRate || item.status == .unknown { "loading" } else { "paused" }
        let position = player.currentTime().seconds
        let now = Report(state: state, position: position.isFinite ? position : 0, duration: duration)
        guard now != last else { return }
        let isOther = now.state != last?.state || now.duration != last?.duration
        last = now
        call.reply(now)
        if isOther { onChange?() }
    }
}

@objc(UxidePlayers)
final class UxidePlayers: NSObject, UxidePlaysSound {
    private(set) static var all: [Int: UxidePlayback] = [:]
    static var isHeard: Bool { all.values.contains { $0.isPlaying && $0.player.volume > 0 } }
    /// Short sounds, until they have ended or could not be loaded.
    private var sounds: [ObjectIdentifier: (AVPlayer, NSKeyValueObservation)] = [:]

    /// Says how the app uses the sound, unless it records: that would end the recording.
    static func use(_ category: AVAudioSession.Category) {
        let session = AVAudioSession.sharedInstance()
        if session.category != .playAndRecord { try? session.setCategory(category) }
    }

    @objc func open(_ call: UxideCall) {
        guard let url = URL(string: call.string("url")) else { return call.fail("not an address: \(call.string("url"))") }
        let id = call.int("id")
        let playback = UxidePlayback(url, call)
        Self.all[id] = playback
        call.onCancel {
            playback.stop()
            if Self.all[id] === playback { Self.all[id] = nil }
        }
    }

    @objc func act(_ call: UxideCall) {
        let playback = Self.all[call.int("id")]
        if call.string("what") == "full", let playback {
            let screen = AVPlayerViewController()
            screen.player = playback.player
            call.controller?.present(screen, animated: true) { playback.play() }
        } else {
            playback?.act(call.string("what"), call.double("value"))
        }
        call.reply()
    }

    @objc func sound(_ call: UxideCall) {
        call.reply()
        guard let url = URL(string: call.string("url")) else { return }
        // Until something plays that needs more, sounds mix with the music of others.
        if Self.all.isEmpty { Self.use(.ambient) }
        let item = AVPlayerItem(url: url)
        let player = AVPlayer(playerItem: item)
        let id = ObjectIdentifier(item)
        let failed = item.observe(\.status) { [weak self] item, _ in
            if item.status == .failed { DispatchQueue.main.async { self?.forget(item) } }
        }
        sounds[id] = (player, failed)
        for name in [AVPlayerItem.didPlayToEndTimeNotification, AVPlayerItem.failedToPlayToEndTimeNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(soundEnded), name: name, object: item)
        }
        player.play()
    }

    @objc private func soundEnded(_ note: Notification) {
        guard let item = note.object as? AVPlayerItem else { return }
        DispatchQueue.main.async { self.forget(item) }
    }

    private func forget(_ item: AVPlayerItem) {
        NotificationCenter.default.removeObserver(self, name: nil, object: item)
        sounds[ObjectIdentifier(item)] = nil
    }
}

/// Shows the film of a player.
@objc(UxideVideoView)
final class UxideVideoView: UIView, AVPlayerViewControllerDelegate {
    private struct Wanted: Decodable, Equatable { let player, source: Int; let controls, cover: Bool }

    private var wanted: Wanted?
    private var picture: AVPlayerLayer?
    private var screen: AVPlayerViewController?

    @objc var data: String = "" {
        didSet {
            guard let next = try? JSONDecoder().decode(Wanted.self, from: Data(data.utf8)), next != wanted else { return }
            wanted = next
            show()
        }
    }

    private func show() {
        guard let wanted else { return }
        clipsToBounds = true
        let player = UxidePlayers.all[wanted.player]?.player
        let gravity: AVLayerVideoGravity = wanted.cover ? .resizeAspectFill : .resizeAspect
        if wanted.controls {
            // One that has shown another player stays black.
            if let old = screen, old.player !== player { remove(old) }
            let screen = self.screen ?? AVPlayerViewController()
            self.screen = screen
            screen.delegate = self
            screen.player = player
            screen.videoGravity = gravity
            // `Player::keep_playing` tells the lock screen.
            screen.updatesNowPlayingInfoCenter = false
            settle()
        } else {
            if let old = picture, old.player !== player {
                old.removeFromSuperlayer()
                picture = nil
            }
            let picture = self.picture ?? AVPlayerLayer()
            self.picture = picture
            picture.player = player
            picture.videoGravity = gravity
            if picture.superlayer == nil { layer.addSublayer(picture) }
            setNeedsLayout()
        }
    }

    private var playback: UxidePlayback? { wanted.flatMap { UxidePlayers.all[$0.player] } }

    func playerViewControllerWillStartPictureInPicture(_: AVPlayerViewController) { playback?.isInPicture = true }
    func playerViewControllerDidStopPictureInPicture(_: AVPlayerViewController) { playback?.isInPicture = false }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture?.frame = bounds
        CATransaction.commit()
        screen?.view.frame = bounds
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        settle()
    }

    private func remove(_ old: AVPlayerViewController) {
        old.willMove(toParent: nil)
        old.view.removeFromSuperview()
        old.removeFromParent()
        old.player = nil
        screen = nil
    }

    /// The controls are a controller of the system, which wants to be inside of
    /// the one that this view is in.
    private func settle() {
        guard let screen else { return }
        guard window != nil else {
            screen.willMove(toParent: nil)
            screen.view.removeFromSuperview()
            return screen.removeFromParent()
        }
        guard screen.parent == nil else { return }
        var next: UIResponder? = self
        while let one = next, !(one is UIViewController) { next = one.next }
        guard let parent = next as? UIViewController else { return }
        parent.addChild(screen)
        screen.view.frame = bounds
        addSubview(screen.view)
        screen.didMove(toParent: parent)
    }
}
