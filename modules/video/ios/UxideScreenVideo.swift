// For: UxideScreenVideo
// The native half of `ScreenVideo` in ../mod.rs.
import ReplayKit
import UIKit
import VideoToolbox

@objc(UxideScreenVideo)
final class UxideScreenVideo: NSObject, RPScreenRecorderDelegate {
    private let frames = FrameMaker()
    private var isRunning = false
    private var listener: UxideCall?
    #if targetEnvironment(simulator)
    private var timer: Timer?
    #endif

    @objc func start(_ call: UxideCall) {
        // Another start takes the place of the one before, which goes on giving frames.
        guard !isRunning else { return call.reply(String?.none) }
        #if targetEnvironment(simulator)
        // Its recorder starts, and gives no frames. The app draws its own screen instead, a few times each second.
        isRunning = true
        timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in self?.draw() }
        call.reply(String?.none)
        #else
        let recorder = RPScreenRecorder.shared()
        guard recorder.isAvailable else { return call.fail("iOS does not let the app take its screen now") }
        // The sound of a call is somebody else's.
        recorder.isMicrophoneEnabled = false
        recorder.delegate = self
        recorder.startCapture { [frames] sample, kind, problem in
            guard problem == nil, kind == .video, let picture = CMSampleBufferGetImageBuffer(sample) else { return }
            frames.give(picture, at: CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample)))
        } completionHandler: { problem in
            DispatchQueue.main.async {
                if let problem { return call.fail(problem.localizedDescription) }
                self.isRunning = true
                call.reply(String?.none)
            }
        }
        #endif
    }

    @objc func stop(_ call: UxideCall) {
        if isRunning {
            isRunning = false
            #if targetEnvironment(simulator)
            timer?.invalidate()
            timer = nil
            #else
            RPScreenRecorder.shared().stopCapture { _ in }
            #endif
        }
        call.reply()
    }

    @objc func ended(_ call: UxideCall) {
        listener = call
        call.onCancel { [weak self, weak call] in if self?.listener === call { self?.listener = nil } }
    }

    func screenRecorder(
        _ recorder: RPScreenRecorder, didStopRecordingWith preview: RPPreviewViewController?, error: Error?
    ) {
        DispatchQueue.main.async {
            // The app has not asked for it.
            guard self.isRunning else { return }
            self.isRunning = false
            self.listener?.reply()
        }
    }

    #if targetEnvironment(simulator)
    private func draw() {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let windows = scenes.flatMap(\.windows).filter { !$0.isHidden }.sorted { $0.windowLevel < $1.windowLevel }
        guard UIApplication.shared.applicationState == .active, let size = windows.first?.bounds.size else { return }
        var made: CVPixelBuffer?
        let traits = [kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary] as CFDictionary
        CVPixelBufferCreate(nil, Int(size.width), Int(size.height), kCVPixelFormatType_32BGRA, traits, &made)
        guard let made else { return }
        CVPixelBufferLockBaseAddress(made, [])
        let context = CGContext(
            data: CVPixelBufferGetBaseAddress(made), width: Int(size.width), height: Int(size.height), bitsPerComponent: 8,
            bytesPerRow: CVPixelBufferGetBytesPerRow(made), space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        if let context {
            context.translateBy(x: 0, y: CGFloat(Int(size.height)))
            context.scaleBy(x: 1, y: -1)
            UIGraphicsPushContext(context)
            for window in windows { window.drawHierarchy(in: window.frame, afterScreenUpdates: false) }
            UIGraphicsPopContext()
        }
        CVPixelBufferUnlockBaseAddress(made, [])
        frames.give(made, at: CACurrentMediaTime())
    }
    #endif
}

/// Makes frames for Rust of pictures in any format: smaller, and in the colors that calls have.
private final class FrameMaker {
    private var session: VTPixelTransferSession?
    private var pool: CVPixelBufferPool?
    private var size = (0, 0)

    func give(_ picture: CVPixelBuffer, at seconds: Double) {
        let (width, height) = (CVPixelBufferGetWidth(picture), CVPixelBufferGetHeight(picture))
        let part = min(1, 1280 / Double(max(width, height, 1)))
        // Encoders want even sizes.
        let wanted = (max(2, Int(Double(width) * part) / 2 * 2), max(2, Int(Double(height) * part) / 2 * 2))
        if pool == nil || size != wanted { prepare(wanted) }
        guard let session, let pool else { return }
        var made: CVPixelBuffer?
        CVPixelBufferPoolCreatePixelBuffer(nil, pool, &made)
        guard let made, VTPixelTransferSessionTransferImage(session, from: picture, to: made) == noErr else { return }
        CVPixelBufferLockBaseAddress(made, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(made, .readOnly) }
        guard let y = CVPixelBufferGetBaseAddressOfPlane(made, 0), let uv = CVPixelBufferGetBaseAddressOfPlane(made, 1)
        else { return }
        uxide_video_taken(
            true, UInt32(wanted.0), UInt32(wanted.1), Int64(seconds * 1_000_000),
            y.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(made, 0),
            uv.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(made, 1))
    }

    private func prepare(_ wanted: (Int, Int)) {
        size = wanted
        pool = nil
        if session == nil {
            VTPixelTransferSessionCreate(allocator: nil, pixelTransferSessionOut: &session)
            if let session {
                VTSessionSetProperty(
                    session, key: kVTPixelTransferPropertyKey_DestinationYCbCrMatrix, value: kCVImageBufferYCbCrMatrix_ITU_R_601_4)
            }
        }
        let traits: [CFString: Any] = [
            kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            kCVPixelBufferWidthKey: wanted.0, kCVPixelBufferHeightKey: wanted.1,
            kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
        ]
        CVPixelBufferPoolCreate(nil, nil, traits as CFDictionary, &pool)
    }
}
