import PhotosUI
import Security
import UIKit
import UniformTypeIdentifiers
import UserNotifications

// The native half of crates/uxide/src/device.rs, written like the modules of an app.

/// Hands links to the Rust app, and keeps the one that started the app until
/// the app is there.
enum UxideLinks {
    private static var started = false
    private static var waiting: String?

    static func open(_ link: String) {
        guard started else { return waiting = link }
        NotificationCenter.default.post(name: Notification.Name("UxideOpenLink"), object: link as NSString)
    }

    static func start() {
        started = true
        if let link = waiting { open(link) }
        waiting = nil
    }
}

/// Secrets in the Keychain. They stay on this device.
@objc(UxideSecrets)
final class UxideSecrets: NSObject {
    private func query(_ key: String) -> [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "uxide." + (Bundle.main.bundleIdentifier ?? "app"),
            kSecAttrAccount: key,
        ]
    }

    @objc func get(_ call: UxideCall) {
        var query = query(call.string("key"))
        query[kSecReturnData] = true
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        switch (status, found as? Data) {
        case (errSecSuccess, let data?): call.reply(String(decoding: data, as: UTF8.self))
        case (errSecItemNotFound, _): call.reply(String?.none)
        default: call.fail(message(status))
        }
    }

    @objc func set(_ call: UxideCall) {
        var query = query(call.string("key"))
        SecItemDelete(query as CFDictionary)
        query[kSecValueData] = Data(call.string("value").utf8)
        query[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(query as CFDictionary, nil)
        if status == errSecSuccess { call.reply() } else { call.fail(message(status)) }
    }

    @objc func remove(_ call: UxideCall) {
        SecItemDelete(query(call.string("key")) as CFDictionary)
        call.reply()
    }

    private func message(_ status: OSStatus) -> String {
        SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)"
    }
}

/// Notifications the app plans itself.
@objc(UxideNotifications)
final class UxideNotifications: NSObject {
    private var center: UNUserNotificationCenter { .current() }

    @objc func ask(_ call: UxideCall) {
        center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in call.reply(granted) }
    }

    @objc func show(_ call: UxideCall) {
        let content = UNMutableNotificationContent()
        content.title = call.string("title")
        content.body = call.string("text")
        content.sound = .default
        content.userInfo = ["link": call.string("link")]
        let seconds = call.double("seconds")
        let trigger = seconds > 0 ? UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false) : nil
        center.add(UNNotificationRequest(identifier: call.string("id"), content: content, trigger: trigger)) { error in
            if let error { call.fail(error.localizedDescription) } else { call.reply() }
        }
    }

    @objc func cancel(_ call: UxideCall) {
        center.removePendingNotificationRequests(withIdentifiers: [call.string("id")])
        center.removeDeliveredNotifications(withIdentifiers: [call.string("id")])
        call.reply()
    }
}

/// Shows notifications while the app is open too, and opens their links.
final class UxideAppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) { done([.banner, .list, .sound]) }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let link = response.notification.request.content.userInfo["link"] as? String ?? ""
        if !link.isEmpty { DispatchQueue.main.async { UxideLinks.open(link) } }
        done()
    }
}

/// Photos and files the user picks, copied to a place the app may read.
@objc(UxideFiles)
final class UxideFiles: NSObject, PHPickerViewControllerDelegate, UIImagePickerControllerDelegate,
    UINavigationControllerDelegate, UIDocumentPickerDelegate, UIAdaptivePresentationControllerDelegate {
    private struct Picked: Encodable {
        let url: String
        let name: String
        let mime: String
        let size: Int
    }

    private var call: UxideCall?

    private func present(_ picker: UIViewController, for call: UxideCall) {
        self.call?.reply(Picked?.none)
        self.call = call
        picker.presentationController?.delegate = self
        call.controller?.present(picker, animated: true)
    }

    private func finish(_ picked: Picked?) {
        call?.reply(picked)
        call = nil
    }

    @objc func pickPhoto(_ call: UxideCall) {
        var options = PHPickerConfiguration()
        options.filter = .images
        let picker = PHPickerViewController(configuration: options)
        picker.delegate = self
        present(picker, for: call)
    }

    @objc func takePhoto(_ call: UxideCall) {
        guard UIImagePickerController.isSourceTypeAvailable(.camera) else { return pickPhoto(call) }
        // Without this text iOS closes the app.
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            return call.fail("add NSCameraUsageDescription under [ios.info] in uxide.toml")
        }
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = self
        present(picker, for: call)
    }

    @objc func pickFile(_ call: UxideCall) {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.delegate = self
        present(picker, for: call)
    }

    func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
        picker.dismiss(animated: true)
        guard let provider = results.first?.itemProvider else { return finish(nil) }
        let name = provider.suggestedName ?? "photo"
        provider.loadDataRepresentation(forTypeIdentifier: UTType.image.identifier) { data, error in
            guard let data, let image = UIImage(data: data) else {
                let message = error?.localizedDescription ?? "the photo could not be read"
                return DispatchQueue.main.async { self.call?.fail(message); self.call = nil }
            }
            self.save(image, name: name)
        }
    }

    func imagePickerController(
        _ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
    ) {
        picker.dismiss(animated: true)
        guard let image = info[.originalImage] as? UIImage else { return finish(nil) }
        DispatchQueue.global(qos: .userInitiated).async { self.save(image, name: "photo") }
    }

    func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
        picker.dismiss(animated: true)
        finish(nil)
    }

    func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let url = urls.first else { return finish(nil) }
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        finish(Picked(url: url.absoluteString, name: url.lastPathComponent, mime: mime, size: size))
    }

    func documentPickerWasCancelled(_ picker: UIDocumentPickerViewController) { finish(nil) }

    /// Swiped away.
    func presentationControllerDidDismiss(_ controller: UIPresentationController) { finish(nil) }

    /// Writes the photo as an upright JPEG that is not larger than needed.
    private func save(_ image: UIImage, name: String) {
        let pixels = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        let shrink = min(1, 2560 / max(pixels.width, pixels.height))
        let size = CGSize(width: (pixels.width * shrink).rounded(), height: (pixels.height * shrink).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let data = UIGraphicsImageRenderer(size: size, format: format).jpegData(withCompressionQuality: 0.85) { _ in
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".jpg")
        do {
            try data.write(to: file)
        } catch {
            return DispatchQueue.main.async { self.call?.fail(error.localizedDescription); self.call = nil }
        }
        let picked = Picked(url: file.absoluteString, name: name + ".jpg", mime: "image/jpeg", size: data.count)
        DispatchQueue.main.async { self.finish(picked) }
    }
}
