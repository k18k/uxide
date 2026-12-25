import PhotosUI
import SQLite3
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
        call.show(picker)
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

extension UxideCall {
    /// Presents a screen of the system in the app's appearance.
    func show(_ screen: UIViewController) {
        let below = controller
        let style = appearance(of: below)
        screen.overrideUserInterfaceStyle = style
        // The sheet around the screen has an appearance of its own.
        if style != .unspecified { screen.presentationController?.traitOverrides.userInterfaceStyle = style }
        below?.present(screen, animated: true)
    }

    /// The appearance the app chose. The app's own controller has it, and that
    /// one is inside the controller of SwiftUI.
    private func appearance(of controller: UIViewController?) -> UIUserInterfaceStyle {
        guard let controller else { return .unspecified }
        if controller.overrideUserInterfaceStyle != .unspecified { return controller.overrideUserInterfaceStyle }
        return controller.children.lazy.map(appearance).first { $0 != .unspecified } ?? .unspecified
    }
}

/// Files the app hands out.
@objc(UxideExports)
final class UxideExports: NSObject, UIDocumentPickerDelegate {
    private var call: UxideCall?

    /// Writes the file into a folder of its own, so that it keeps its name.
    private func write(_ call: UxideCall) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let file = folder.appendingPathComponent(call.string("name"))
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try (Data(base64Encoded: call.string("data")) ?? Data()).write(to: file)
            return file
        } catch {
            call.fail(error.localizedDescription)
            return nil
        }
    }

    /// A copy under the name it should have. It takes no space of its own on iOS.
    private func copy(_ call: UxideCall) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let file = folder.appendingPathComponent(call.string("name"))
        do {
            guard let source = URL(string: call.string("url")), source.isFileURL else { throw CocoaError(.fileNoSuchFile) }
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: source, to: file)
            return file
        } catch {
            call.fail(error.localizedDescription)
            return nil
        }
    }

    @objc func share(_ call: UxideCall) { if let file = write(call) { share(file, call) } }
    @objc func shareFile(_ call: UxideCall) { if let file = copy(call) { share(file, call) } }
    @objc func save(_ call: UxideCall) { if let file = write(call) { save(file, call) } }
    @objc func saveFile(_ call: UxideCall) { if let file = copy(call) { save(file, call) } }

    private func share(_ file: URL, _ call: UxideCall) {
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        // An iPad shows it as a bubble, which has to point somewhere.
        if let popover = sheet.popoverPresentationController, let view = call.controller?.view {
            popover.sourceView = view
            popover.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 0, height: 0)
            popover.permittedArrowDirections = []
        }
        call.show(sheet)
        call.reply()
    }

    private func save(_ file: URL, _ call: UxideCall) {
        self.call?.reply(false)
        self.call = call
        let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: true)
        picker.delegate = self
        call.show(picker)
    }

    private func finish(_ saved: Bool) {
        call?.reply(saved)
        call = nil
    }

    func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { finish(true) }
    func documentPickerWasCancelled(_ picker: UIDocumentPickerViewController) { finish(false) }
}

/// The calendar and the clock of the system, in a sheet.
@objc(UxideDates)
final class UxideDates: NSObject {
    @objc func pickDate(_ call: UxideCall) { pick(call, mode: .date, format: "yyyy-MM-dd") }
    @objc func pickTime(_ call: UxideCall) { pick(call, mode: .time, format: "HH:mm") }

    private func pick(_ call: UxideCall, mode: UIDatePicker.Mode, format: String) {
        let text = DateFormatter()
        text.locale = Locale(identifier: "en_US_POSIX")
        text.dateFormat = format
        let picker = UIDatePicker()
        picker.datePickerMode = mode
        picker.preferredDatePickerStyle = mode == .time ? .wheels : .inline
        picker.date = text.date(from: call.string("start")) ?? Date()
        picker.translatesAutoresizingMaskIntoConstraints = false

        let screen = UIViewController()
        screen.view.backgroundColor = .systemBackground
        screen.view.addSubview(picker)
        let place = screen.view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            picker.topAnchor.constraint(equalTo: place.topAnchor),
            picker.leadingAnchor.constraint(equalTo: place.leadingAnchor, constant: 16),
            picker.trailingAnchor.constraint(equalTo: place.trailingAnchor, constant: -16),
            // Without a limit for its height the calendar can lay itself out forever.
            picker.bottomAnchor.constraint(lessThanOrEqualTo: place.bottomAnchor),
        ])
        let sheet = UINavigationController(rootViewController: screen)
        // Tall enough for a month with six weeks, also where half the screen is not.
        let height: CGFloat = mode == .date ? 470 : 320
        sheet.sheetPresentationController?.detents = [.custom { min(height, $0.maximumDetentValue) }]
        // Only the buttons close it, so there is always an answer.
        sheet.isModalInPresentation = true
        screen.navigationItem.leftBarButtonItem = UIBarButtonItem(
            systemItem: .cancel,
            primaryAction: UIAction { _ in sheet.dismiss(animated: true); call.reply(String?.none) }
        )
        screen.navigationItem.rightBarButtonItem = UIBarButtonItem(
            systemItem: .done,
            primaryAction: UIAction { _ in sheet.dismiss(animated: true); call.reply(text.string(from: picker.date)) }
        )
        call.show(sheet)
    }
}

/// SQLite databases in the app's own folder.
@objc(UxideDatabase)
final class UxideDatabase: NSObject {
    private enum Value: Codable {
        case null, integer(Int64), real(Double), text(String)

        init(from decoder: Decoder) throws {
            let value = try decoder.singleValueContainer()
            if value.decodeNil() {
                self = .null
            } else if let integer = try? value.decode(Int64.self) {
                self = .integer(integer)
            } else if let real = try? value.decode(Double.self) {
                self = .real(real)
            } else {
                self = .text(try value.decode(String.self))
            }
        }

        func encode(to encoder: Encoder) throws {
            var value = encoder.singleValueContainer()
            switch self {
            case .null: try value.encodeNil()
            case .integer(let integer): try value.encode(integer)
            case .real(let real): try value.encode(real)
            case .text(let text): try value.encode(text)
            }
        }
    }

    private struct Work: Decodable {
        struct Step: Decodable {
            let sql: String
            let values: [Value]
        }
        let file: String
        let steps: [Step]
    }

    private struct Problem: Error { let message: String }

    /// One statement after another, away from the main thread.
    private let queue = DispatchQueue(label: "uxide.database")
    private var open: [String: OpaquePointer] = [:]

    @objc func run(_ call: UxideCall) {
        queue.async {
            do {
                call.reply(try self.run(call.decode(Work.self)))
            } catch let problem as Problem {
                call.fail(problem.message)
            } catch {
                call.fail(error.localizedDescription)
            }
        }
    }

    private func run(_ work: Work) throws -> [[[Value]]] {
        let database = try database(work.file)
        _ = try run("BEGIN IMMEDIATE", [], on: database)
        do {
            let answers = try work.steps.map { try run($0.sql, $0.values, on: database) }
            _ = try run("COMMIT", [], on: database)
            return answers
        } catch {
            _ = try? run("ROLLBACK", [], on: database)
            throw error
        }
    }

    private func database(_ file: String) throws -> OpaquePointer {
        if let database = open[file] { return database }
        guard !file.isEmpty, !file.contains("/") else { throw Problem(message: "`\(file)` is not a file name") }
        let folder = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )
        var database: OpaquePointer?
        guard sqlite3_open(folder.appendingPathComponent(file).path, &database) == SQLITE_OK, let database else {
            let problem = problem(database)
            sqlite3_close(database)
            throw problem
        }
        open[file] = database
        return database
    }

    private func problem(_ database: OpaquePointer?) -> Problem {
        Problem(message: sqlite3_errmsg(database).map { String(cString: $0) } ?? "the database could not be opened")
    }

    private func run(_ sql: String, _ values: [Value], on database: OpaquePointer) throws -> [[Value]] {
        var statement: OpaquePointer?
        guard sqlite3_prepare_v2(database, sql, -1, &statement, nil) == SQLITE_OK else { throw problem(database) }
        defer { sqlite3_finalize(statement) }
        guard sqlite3_bind_parameter_count(statement) == values.count else {
            throw Problem(message: "\(values.count) values for the \(sqlite3_bind_parameter_count(statement)) places in: \(sql)")
        }
        // Tells SQLite to copy a text before it is gone.
        let copy = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        for (index, value) in values.enumerated() {
            let place = Int32(index + 1)
            switch value {
            case .null: sqlite3_bind_null(statement, place)
            case .integer(let integer): sqlite3_bind_int64(statement, place, integer)
            case .real(let real): sqlite3_bind_double(statement, place, real)
            case .text(let text): sqlite3_bind_text(statement, place, text, -1, copy)
            }
        }
        var rows: [[Value]] = []
        while true {
            switch sqlite3_step(statement) {
            case SQLITE_DONE: return rows
            case SQLITE_ROW: rows.append((0..<sqlite3_column_count(statement)).map { column(statement, $0) })
            default: throw problem(database)
            }
        }
    }

    private func column(_ statement: OpaquePointer?, _ index: Int32) -> Value {
        switch sqlite3_column_type(statement, index) {
        case SQLITE_NULL: .null
        case SQLITE_INTEGER: .integer(sqlite3_column_int64(statement, index))
        case SQLITE_FLOAT: .real(sqlite3_column_double(statement, index))
        default: .text(sqlite3_column_text(statement, index).map { String(cString: $0) } ?? "")
        }
    }
}
