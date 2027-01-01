// For: UxideVideoFrames
// The native half of the element `VideoFrames` in ../mod.rs.
import AVFoundation
import UIKit

@objc(UxideVideoFrames)
final class UxideVideoFrames: UIView {
    private struct Wanted: Decodable { let feed: UInt32; let mirrored, whole: Bool }

    /// The link to the screen would keep the view alive.
    private final class Pulse: NSObject {
        weak var view: UxideVideoFrames?
        @objc func tick() { view?.look() }
    }

    /// Writes frames into buffers for the screen. Away from the main thread, which draws the rest of the app, and for
    /// all views one after the other. Only used on that queue.
    private final class Writer {
        private var pool: CVPixelBufferPool?
        private var size: (UInt32, UInt32) = (0, 0)

        func write(_ feed: UInt32, _ width: UInt32, _ height: UInt32) -> CVPixelBuffer? {
            guard let buffer = buffer(width, height) else { return nil }
            CVPixelBufferLockBaseAddress(buffer, [])
            defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
            let y = CVPixelBufferGetBaseAddressOfPlane(buffer, 0)?.assumingMemoryBound(to: UInt8.self)
            let uv = CVPixelBufferGetBaseAddressOfPlane(buffer, 1)?.assumingMemoryBound(to: UInt8.self)
            let isWritten = uxide_video_write(
                feed, width, height, y, CVPixelBufferGetBytesPerRowOfPlane(buffer, 0),
                uv, CVPixelBufferGetBytesPerRowOfPlane(buffer, 1))
            return isWritten ? buffer : nil
        }

        private func buffer(_ width: UInt32, _ height: UInt32) -> CVPixelBuffer? {
            if pool == nil || size != (width, height) {
                size = (width, height)
                pool = nil
                let wanted: [CFString: Any] = [
                    kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                    kCVPixelBufferWidthKey: Int(width), kCVPixelBufferHeightKey: Int(height),
                    kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
                ]
                CVPixelBufferPoolCreate(nil, nil, wanted as CFDictionary, &pool)
            }
            guard let pool else { return nil }
            var buffer: CVPixelBuffer?
            CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer)
            return buffer
        }
    }

    private static let work = DispatchQueue(label: "uxide.frames", qos: .userInteractive)

    private let picture = AVSampleBufferDisplayLayer()
    private var wanted = Wanted(feed: 0, mirrored: false, whole: false)
    private var link: CADisplayLink?
    private let writer = Writer()
    private var isWriting = false
    private var count: UInt32 = 0
    /// Of the frame on the screen, before it is turned.
    private var size = CGSize.zero
    private var rotation = 0

    @objc var data = "" {
        didSet {
            guard let next = try? JSONDecoder().decode(Wanted.self, from: Data(data.utf8)) else { return }
            if next.feed != wanted.feed { count = 0 }
            wanted = next
            picture.videoGravity = next.whole ? .resizeAspect : .resizeAspectFill
            setNeedsLayout()
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        clipsToBounds = true
        isUserInteractionEnabled = false
        picture.videoGravity = .resizeAspectFill
        layer.addSublayer(picture)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        link?.invalidate()
        link = nil
        guard window != nil else { return }
        let pulse = Pulse()
        pulse.view = self
        let link = CADisplayLink(target: pulse, selector: #selector(Pulse.tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 60, preferred: 30)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let isTurned = rotation % 180 != 0
        picture.bounds = CGRect(origin: .zero, size: isTurned ? CGSize(width: bounds.height, height: bounds.width) : bounds.size)
        picture.position = CGPoint(x: bounds.midX, y: bounds.midY)
        let turn = CGAffineTransform(rotationAngle: CGFloat(rotation) * .pi / 180)
        picture.setAffineTransform(wanted.mirrored ? turn.concatenating(CGAffineTransform(scaleX: -1, y: 1)) : turn)
        CATransaction.commit()
    }

    private func look() {
        // The one before is still being written.
        guard !isWriting else { return }
        var found: [UInt32] = [0, 0, 0, 0]
        guard uxide_video_newer(wanted.feed, count, &found) else { return }
        count = found[0]
        guard found[1] > 0 else { return picture.sampleBufferRenderer.flush(removingDisplayedImage: true) }
        isWriting = true
        let (feed, writer) = (wanted.feed, writer)
        Self.work.async { [weak self] in
            let buffer = writer.write(feed, found[1], found[2])
            DispatchQueue.main.async { self?.show(buffer, of: feed, found) }
        }
    }

    private func show(_ buffer: CVPixelBuffer?, of feed: UInt32, _ found: [UInt32]) {
        isWriting = false
        guard feed == wanted.feed else { return }
        // Another frame has come meanwhile, or none: the next look finds it.
        guard let buffer else { return count = 0 }
        let next = CGSize(width: Int(found[1]), height: Int(found[2]))
        if size != next || rotation != Int(found[3]) {
            (size, rotation) = (next, Int(found[3]))
            setNeedsLayout()
        }
        show(buffer)
    }

    private func show(_ buffer: CVPixelBuffer) {
        var format: CMVideoFormatDescription?
        CMVideoFormatDescriptionCreateForImageBuffer(allocator: nil, imageBuffer: buffer, formatDescriptionOut: &format)
        guard let format else { return }
        var timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: .zero, decodeTimeStamp: .invalid)
        var sample: CMSampleBuffer?
        CMSampleBufferCreateReadyWithImageBuffer(
            allocator: nil, imageBuffer: buffer, formatDescription: format, sampleTiming: &timing, sampleBufferOut: &sample)
        guard let sample else { return }
        let marks = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: true) as? [NSMutableDictionary]
        marks?.first?[kCMSampleAttachmentKey_DisplayImmediately] = true
        let renderer = picture.sampleBufferRenderer
        // After the app was behind, iOS wants a new beginning.
        if renderer.status == .failed || renderer.requiresFlushToResumeDecoding { renderer.flush() }
        renderer.enqueue(sample)
    }
}
