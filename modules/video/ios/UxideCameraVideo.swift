// For: UxideCameraVideo
// The native half of `CameraVideo` in ../mod.rs.
import AVFoundation
import UIKit

@objc(UxideCameraVideo)
final class UxideCameraVideo: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    private var session: AVCaptureSession?
    private let frames = DispatchQueue(label: "uxide.camera", qos: .userInitiated)
    /// Counts on the queue of the frames.
    private var taken = 0
    #if targetEnvironment(simulator)
    private var made: MadeUpCamera?
    #endif

    override init() {
        super.init()
        let center = NotificationCenter.default
        // iOS gives no camera to an app that nobody sees, such as one behind the screen of a call, and takes it away
        // for other apps. It does not always give it back by itself.
        for name in [UIApplication.didBecomeActiveNotification, AVCaptureSession.interruptionEndedNotification] {
            center.addObserver(self, selector: #selector(goOn), name: name, object: nil)
        }
        center.addObserver(self, selector: #selector(failed), name: AVCaptureSession.runtimeErrorNotification, object: nil)
    }

    @objc private func goOn() {
        #if targetEnvironment(simulator)
        DispatchQueue.main.async { if UIApplication.shared.applicationState == .active { self.made?.run() } }
        #endif
        DispatchQueue.main.async {
            guard let session = self.session, UIApplication.shared.applicationState == .active else { return }
            self.frames.async { if !session.isRunning { session.startRunning() } }
        }
    }

    @objc private func failed(_ note: Notification) {
        NSLog("The camera has stopped: %@", String(describing: note.userInfo?[AVCaptureSessionErrorKey]))
        // After a moment: the same error would come again at once.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.goOn() }
    }

    @objc func start(_ call: UxideCall) {
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            return call.fail("add NSCameraUsageDescription under [ios.info] in uxide.toml")
        }
        AVCaptureDevice.requestAccess(for: .video) { granted in
            DispatchQueue.main.async {
                if granted { self.open(call) } else { call.fail("The app may not use the camera") }
            }
        }
    }

    private func open(_ call: UxideCall) {
        end()
        let isFront = call.bool("front")
        #if targetEnvironment(simulator)
        made = MadeUpCamera(isFront: isFront, queue: frames)
        goOn()
        return call.reply(String?.none)
        #else
        let session = AVCaptureSession()
        // Some iPads have only one.
        guard let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: isFront ? .front : .back)
                ?? AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input) else {
            return call.fail("This device has no camera")
        }
        session.beginConfiguration()
        // The sound of a call is somebody else's.
        session.automaticallyConfiguresApplicationAudioSession = false
        session.sessionPreset = .hd1280x720
        session.addInput(input)
        let output = AVCaptureVideoDataOutput()
        output.videoSettings = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        ]
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: frames)
        if session.canAddOutput(output) { session.addOutput(output) }
        // Other apps beside this one, as on an iPad, do not end it where iOS allows that.
        if session.isMultitaskingCameraAccessSupported { session.isMultitaskingCameraAccessEnabled = true }
        session.commitConfiguration()
        self.session = session
        turn()
        // It takes a moment, which must not hold up the screen. Behind others it waits for its turn.
        goOn()
        call.reply(String?.none)
        #endif
    }

    /// Turns the pictures so that they stand upright on the screen as it is held now. Without an angle they lie
    /// as the sensor does, which is on its side in a phone that is held upright.
    private func turn() {
        guard let session, let input = session.inputs.first as? AVCaptureDeviceInput,
              let connection = session.outputs.first?.connection(with: .video) else { return }
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let isFront = input.device.position == .front
        let angle: CGFloat
        switch scenes.first?.interfaceOrientation {
        // The two cameras look in opposite directions, so sideways they are turned in opposite ones.
        case .landscapeRight: angle = isFront ? 180 : 0
        case .landscapeLeft: angle = isFront ? 0 : 180
        case .portraitUpsideDown: angle = 270
        default: angle = 90
        }
        if connection.videoRotationAngle != angle, connection.isVideoRotationAngleSupported(angle) {
            connection.videoRotationAngle = angle
        }
    }

    private func end() {
        #if targetEnvironment(simulator)
        made?.stop()
        made = nil
        #endif
        guard let session else { return }
        self.session = nil
        frames.async { session.stopRunning() }
    }

    @objc func stop(_ call: UxideCall) {
        end()
        call.reply()
    }

    func captureOutput(_: AVCaptureOutput, didOutput sample: CMSampleBuffer, from _: AVCaptureConnection) {
        // iOS does not tell when the screen has turned, only when the phone has, which comes before it.
        taken += 1
        if taken % 10 == 0 { DispatchQueue.main.async { self.turn() } }
        guard let picture = CMSampleBufferGetImageBuffer(sample) else { return }
        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        guard let y = CVPixelBufferGetBaseAddressOfPlane(picture, 0), let uv = CVPixelBufferGetBaseAddressOfPlane(picture, 1)
        else { return }
        let time = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample))
        uxide_video_taken(
            false, UInt32(CVPixelBufferGetWidth(picture)), UInt32(CVPixelBufferGetHeight(picture)), Int64(time * 1_000_000),
            y.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(picture, 0),
            uv.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(picture, 1))
    }
}

#if targetEnvironment(simulator)
/// A simulator has no camera. This gives frames of the same size and as often, so that what comes after the camera can
/// be tried: a bar that moves down, and a white corner at the top left, which shows how the picture is turned and
/// mirrored. The front camera is blue and the back one green. Like a real one it gives nothing while nobody sees the app.
private final class MadeUpCamera {
    private let isFront: Bool
    private let queue: DispatchQueue
    private var timer: DispatchSourceTimer?
    private var hidden: NSObjectProtocol?
    private var count = 0

    init(isFront: Bool, queue: DispatchQueue) {
        (self.isFront, self.queue) = (isFront, queue)
        hidden = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.stop() }
    }

    deinit {
        timer?.cancel()
        hidden.map(NotificationCenter.default.removeObserver)
    }

    func run() {
        guard timer == nil else { return }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: 1.0 / 30)
        timer.setEventHandler { [weak self] in self?.give() }
        timer.resume()
        self.timer = timer
    }

    func stop() {
        timer?.cancel()
        timer = nil
    }

    /// The size follows the screen, as that of a camera does. Asked on the main thread.
    private func isWide() -> Bool {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.first?.interfaceOrientation.isLandscape == true
    }

    private var wide = false

    private func give() {
        if count % 10 == 0 {
            DispatchQueue.main.async {
                let wide = self.isWide()
                self.queue.async { self.wide = wide }
            }
        }
        let (width, height) = wide ? (1280, 720) : (720, 1280)
        // Whole rows at once: without optimization, a loop over each pixel would be too slow.
        var y = [UInt8](repeating: 90, count: width * height)
        let bar = count * 8 % (height - 80)
        y.withUnsafeMutableBytes { all in
            guard let start = all.baseAddress else { return }
            memset(start + bar * width, 180, 80 * width)
            for row in 0..<160 { memset(start + row * width, 235, 160) }
        }
        // Both colors of a pixel in one number: blue has much of the first one, green little of either.
        let color: UInt16 = isFront ? 190 | 100 << 8 : 80 | 80 << 8
        let uv = [UInt16](repeating: color, count: width * height / 4)
        uv.withUnsafeBytes { uv in
            uxide_video_taken(
                false, UInt32(width), UInt32(height), Int64(CACurrentMediaTime() * 1_000_000), y, width,
                uv.bindMemory(to: UInt8.self).baseAddress, width)
        }
        count += 1
    }
}
#endif
