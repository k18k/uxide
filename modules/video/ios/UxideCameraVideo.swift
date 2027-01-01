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
            UInt32(CVPixelBufferGetWidth(picture)), UInt32(CVPixelBufferGetHeight(picture)), Int64(time * 1_000_000),
            y.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(picture, 0),
            uv.assumingMemoryBound(to: UInt8.self), CVPixelBufferGetBytesPerRowOfPlane(picture, 1))
    }
}
