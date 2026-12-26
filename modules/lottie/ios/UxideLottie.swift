// For: UxideLottieView
// The native half of ../mod.rs.
import Lottie
import UIKit

/// The element `Lottie`.
@objc(UxideLottieView)
final class UxideLottieView: UIView {
    private struct Wanted: Decodable {
        let source: String
        let playing: Bool
        let speed: Double
        let progress: Double?
        let `repeat`, cover: Bool
        let still: Double
        let moves: Bool
    }

    private struct Report: Encodable { var ended: Bool?; var error: String? }

    private var wanted: Wanted?
    private var player: LottieAnimationView?
    private var hasEnded = false
    /// Counts what was opened and played, so that an old answer means nothing.
    private var opened = 0
    private var played = 0

    @objc var onEvent: ((String) -> Void)?

    @objc var data = "" {
        didSet {
            guard let next = try? JSONDecoder().decode(Wanted.self, from: Data(data.utf8)) else { return }
            let before = wanted
            wanted = next
            if before?.source != next.source { return open(next) }
            guard player != nil else { return }
            if let progress = next.progress, progress != before?.progress { jump(progress) }
            if next.playing, before?.playing == false, hasEnded { jump(0) }
            follow()
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        clipsToBounds = true
        accessibilityTraits = .image
        NotificationCenter.default.addObserver(
            self, selector: #selector(follow), name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    override func layoutSubviews() {
        super.layoutSubviews()
        player?.frame = bounds
    }

    private func open(_ wanted: Wanted) {
        opened += 1
        let opening = opened
        player?.removeFromSuperview()
        player = nil
        if wanted.source.isEmpty { return }
        guard let url = URL(string: wanted.source) else { return report(Report(error: "this is not an address")) }
        URLSession.shared.dataTask(with: url) { [weak self] data, answer, error in
            let file = Result { try UxideLottieFile.animation(data, answer, error, isInApp: url.isFileURL) }
            DispatchQueue.main.async {
                guard let self, self.opened == opening else { return }
                switch file {
                case .success(let animation): self.show(animation)
                case .failure(let error): self.report(Report(error: (error as? UxideLottieFile.Problem)?.text ?? "\(error)"))
                }
            }
        }.resume()
    }

    private func show(_ animation: LottieAnimation) {
        guard let wanted else { return }
        // What less motion means is decided in `follow`, as on the other platforms.
        let settings = LottieConfiguration(renderingEngine: .automatic, reducedMotionOption: .standardMotion)
        let player = LottieAnimationView(animation: animation, configuration: settings)
        player.contentMode = wanted.cover ? .scaleAspectFill : .scaleAspectFit
        player.loopMode = wanted.repeat ? .loop : .playOnce
        player.backgroundBehavior = .pauseAndRestore
        player.frame = bounds
        addSubview(player)
        self.player = player
        jump(wanted.progress ?? 0)
        follow()
    }

    private func jump(_ place: Double) {
        played += 1
        hasEnded = false
        player?.currentProgress = place
    }

    @objc private func follow() {
        guard let wanted, let player else { return }
        if player.animationSpeed != wanted.speed { player.animationSpeed = wanted.speed }
        guard wanted.playing, !hasEnded else {
            played += 1
            return player.pause()
        }
        if UIAccessibility.isReduceMotionEnabled && !wanted.moves {
            jump(wanted.still)
            if !wanted.repeat { end() }
        } else if !wanted.repeat && player.currentProgress >= 1 {
            end()
        } else if !player.isAnimationPlaying {
            played += 1
            let playing = played
            player.play { [weak self] isOver in
                if isOver, let self, self.played == playing { self.end() }
            }
        }
    }

    private func end() {
        hasEnded = true
        report(Report(ended: true))
    }

    private func report(_ event: Report) {
        guard let json = try? JSONEncoder().encode(event) else { return }
        onEvent?(String(decoding: json, as: UTF8.self))
    }
}

/// Reads a file in JSON, or a `.lottie` file, which is a ZIP archive.
private enum UxideLottieFile {
    struct Problem: Error { let text: String }

    static func animation(_ data: Data?, _ answer: URLResponse?, _ error: Error?, isInApp: Bool) throws -> LottieAnimation {
        guard let data, error == nil else {
            throw Problem(text: isInApp ? "there is no such file in the app" : error?.localizedDescription ?? "no answer")
        }
        if let status = (answer as? HTTPURLResponse)?.statusCode, status >= 400 { throw Problem(text: "status \(status)") }
        let files = data.starts(with: [0x50, 0x4b]) ? try unzip([UInt8](data)) : [:]
        let json = files.isEmpty ? data : try chosen(files)
        guard var animation = object(json), animation["layers"] is [Any], animation["w"] != nil else {
            throw Problem(text: "it is not a Lottie file")
        }
        if let assets = animation["assets"] as? [[String: Any]] {
            animation["assets"] = try assets.map { try withPicture($0, files) }
        }
        do {
            return try LottieAnimation(dictionary: animation)
        } catch {
            throw Problem(text: "it cannot be played: \(error)")
        }
    }

    private static func object(_ json: Data) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: json)) as? [String: Any]
    }

    private static func withPicture(_ asset: [String: Any], _ files: [String: Data]) throws -> [String: Any] {
        // Without a width it is a sound or a part of the animation.
        guard let name = asset["p"] as? String, asset["w"] != nil, !name.hasPrefix("data:") else { return asset }
        guard let picture = files["images/\(name)"] ?? files["i/\(name)"] else {
            throw Problem(text: "it needs the picture \(name), which is not in the file. "
                + "Export it with its pictures inside, or as .lottie")
        }
        var asset = asset
        asset["p"] = "data:image/png;base64,\(picture.base64EncodedString())"
        asset["u"] = ""
        asset["e"] = 1
        return asset
    }

    /// Of several animations in one file the active one, or the first.
    private static func chosen(_ files: [String: Data]) throws -> Data {
        let manifest = files["manifest.json"].flatMap(object) ?? [:]
        let first = (manifest["animations"] as? [[String: Any]])?.first?["id"] as? String
        let active = manifest["activeAnimationId"] as? String ?? (manifest["initial"] as? [String: Any])?["animation"] as? String
        let id = active ?? first ?? ""
        guard let json = files["animations/\(id).json"] ?? files["a/\(id).json"] else {
            throw Problem(text: "there is no animation in the file")
        }
        return json
    }

    private static func unzip(_ bytes: [UInt8]) throws -> [String: Data] {
        let broken = Problem(text: "the file is not complete")
        func number(_ at: Int, _ count: Int) throws -> Int {
            guard at >= 0, at + count <= bytes.count else { throw broken }
            return (0..<count).reduce(0) { $0 | Int(bytes[at + $1]) << (8 * $1) }
        }
        var end = bytes.count - 22
        while end >= 0, try number(end, 4) != 0x0605_4b50 { end -= 1 }
        guard end >= 0 else { throw broken }
        var files: [String: Data] = [:]
        var at = try number(end + 16, 4)
        for _ in 0..<(try number(end + 10, 2)) {
            let isPacked = try number(at + 10, 2) != 0
            let size = try number(at + 20, 4)
            let place = try number(at + 42, 4)
            let nameEnd = try at + 46 + number(at + 28, 2)
            let start = try place + 30 + number(place + 26, 2) + number(place + 28, 2)
            guard nameEnd <= bytes.count, start + size <= bytes.count else { throw broken }
            let name = String(decoding: bytes[(at + 46)..<nameEnd], as: UTF8.self)
            let content = Data(bytes[start..<(start + size)])
            // Apple calls it zlib, and means the plain way of packing that ZIP uses.
            files[name] = isPacked && size > 0 ? try (content as NSData).decompressed(using: .zlib) as Data : content
            at = try nameEnd + number(at + 30, 2) + number(at + 32, 2)
        }
        return files
    }
}
