// For: UxideScanner
import AVFoundation
import UIKit

@objc(UxideScanner)
final class UxideScanner: NSObject {
    fileprivate struct Code: Encodable { let text, kind: String }
    private struct Wanted: Decodable { let kinds: [String] }

    @objc func scan(_ call: UxideCall) { open(call, Set(Screen.kinds.values)) }

    @objc func scanOnly(_ call: UxideCall) {
        let kinds = Set((try? call.decode(Wanted.self))?.kinds ?? [])
        if let unknown = kinds.first(where: { !Screen.kinds.values.contains($0) }) {
            return call.fail("there is no kind of code called `\(unknown)`")
        }
        open(call, kinds)
    }

    private func open(_ call: UxideCall, _ kinds: Set<String>) {
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            return call.fail("add NSCameraUsageDescription under [ios.info] in uxide.toml")
        }
        AVCaptureDevice.requestAccess(for: .video) { granted in
            DispatchQueue.main.async {
                guard granted else { return call.fail("The app may not use the camera") }
                guard let screen = Screen(call, kinds) else { return call.fail("This device has no camera") }
                screen.modalPresentationStyle = .fullScreen
                call.controller?.present(screen, animated: true)
            }
        }
    }
}

private final class Screen: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    static let kinds: [AVMetadataObject.ObjectType: String] = [
        .qr: "qr", .ean13: "ean13", .ean8: "ean8", .code128: "code128", .code39: "code39", .code93: "code93",
        .itf14: "itf", .interleaved2of5: "itf", .upce: "upce", .codabar: "codabar", .dataMatrix: "datamatrix",
        .pdf417: "pdf417", .aztec: "aztec",
    ]

    private let session = AVCaptureSession()
    private let picture: AVCaptureVideoPreviewLayer
    /// The simulator has none: there the screen is without a picture, as the camera of the system is.
    private let camera: AVCaptureDevice?
    private var turning: AVCaptureDevice.RotationCoordinator?
    private var call: UxideCall?

    init?(_ call: UxideCall, _ wanted: Set<String>) {
        let camera = AVCaptureDevice.default(for: .video)
        let input = camera.flatMap { try? AVCaptureDeviceInput(device: $0) }
        #if !targetEnvironment(simulator)
        guard let input, session.canAddInput(input) else { return nil }
        #endif
        self.call = call
        self.camera = camera
        picture = AVCaptureVideoPreviewLayer(session: session)
        super.init(nibName: nil, bundle: nil)
        guard let input else { return }
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: .main)
        output.metadataObjectTypes = output.availableMetadataObjectTypes.filter { Self.kinds[$0].map(wanted.contains) == true }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = camera == nil ? .darkGray : .black
        picture.videoGravity = .resizeAspectFill
        view.layer.addSublayer(picture)
        turning = camera.map { AVCaptureDevice.RotationCoordinator(device: $0, previewLayer: picture) }

        let hint = UILabel()
        hint.text = call?.string("hint")
        hint.textColor = .white
        hint.font = .preferredFont(forTextStyle: .body)
        hint.numberOfLines = 0
        hint.textAlignment = .center
        hint.shadowColor = .black
        let close = UIButton(type: .close, primaryAction: UIAction { [weak self] _ in self?.finish(nil) })
        for part in [hint, close] {
            part.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(part)
        }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            close.topAnchor.constraint(equalTo: safe.topAnchor, constant: 12),
            close.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            hint.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 24),
            hint.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -24),
            hint.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -32),
        ])
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        picture.frame = view.bounds
        if let angle = turning?.videoRotationAngleForHorizonLevelPreview, let connection = picture.connection,
           connection.isVideoRotationAngleSupported(angle) {
            connection.videoRotationAngle = angle
        }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // It takes a moment, which must not hold up the screen.
        DispatchQueue.global(qos: .userInitiated).async { [session, camera] in if camera != nil { session.startRunning() } }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        DispatchQueue.global(qos: .userInitiated).async { [session] in session.stopRunning() }
    }

    func metadataOutput(
        _: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from _: AVCaptureConnection
    ) {
        let codes = objects.compactMap { $0 as? AVMetadataMachineReadableCodeObject }
        guard let code = codes.first(where: { $0.stringValue != nil }), let text = code.stringValue else { return }
        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
        finish(UxideScanner.Code(text: text, kind: Self.kinds[code.type] ?? ""))
    }

    private func finish(_ code: UxideScanner.Code?) {
        guard let call else { return }
        self.call = nil
        dismiss(animated: true) { call.reply(code) }
    }
}
