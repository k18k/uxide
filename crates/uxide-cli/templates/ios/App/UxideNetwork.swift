import Foundation

// The iOS half of crates/uxide/src/network.rs.

/// WebSockets, which stay open until Rust stops listening.
@objc(UxideSockets)
final class UxideSockets: NSObject {
    private var open: [Int: SocketLine] = [:]

    @objc func connect(_ call: UxideCall) {
        let id = call.int("id")
        guard let url = URL(string: call.string("url")), ["ws", "wss"].contains(url.scheme) else {
            return call.reply(["closed": "not the address of a WebSocket: \(call.string("url"))"])
        }
        open[id]?.close()
        let line = SocketLine(call)
        open[id] = line
        call.onCancel { [weak self] in
            line.close()
            if self?.open[id] === line { self?.open[id] = nil }
        }
        line.start(url)
    }

    @objc func send(_ call: UxideCall) {
        open[call.int("id")]?.send(call.string("text"))
        call.reply()
    }
}

/// One connection. Everything here happens on the main thread.
private final class SocketLine: NSObject, URLSessionWebSocketDelegate {
    private let call: UxideCall
    private var session: URLSession?
    private var task: URLSessionWebSocketTask?
    private var heartbeat: Timer?

    init(_ call: UxideCall) { self.call = call }

    func start(_ url: URL) {
        let session = URLSession(configuration: .default, delegate: self, delegateQueue: .main)
        self.session = session
        let task = session.webSocketTask(with: url)
        task.maximumMessageSize = 16 * 1024 * 1024
        self.task = task
        task.resume()
        receive()
    }

    private func receive() {
        task?.receive { [weak self] result in
            DispatchQueue.main.async {
                guard let self, self.task != nil else { return }
                switch result {
                case .success(.string(let text)):
                    self.call.reply(["text": text])
                    self.receive()
                case .success:
                    // Bytes have no way to Rust.
                    self.receive()
                case .failure(let error):
                    self.end(error.localizedDescription)
                }
            }
        }
    }

    func send(_ text: String) {
        // A failure shows up as the end of the connection too.
        task?.send(.string(text)) { _ in }
    }

    func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask, didOpenWithProtocol name: String?) {
        call.reply(["open": true])
        // Finds out about a server that is gone, and keeps the line open.
        heartbeat = Timer.scheduledTimer(withTimeInterval: 25, repeats: true) { [weak self] _ in
            self?.task?.sendPing { error in
                guard let error else { return }
                DispatchQueue.main.async { self?.end(error.localizedDescription) }
            }
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        end(error?.localizedDescription ?? "closed by the server")
    }

    private func end(_ reason: String) {
        guard task != nil else { return }
        close()
        call.reply(["closed": reason])
    }

    func close() {
        heartbeat?.invalidate()
        heartbeat = nil
        task?.cancel(with: .normalClosure, reason: nil)
        task = nil
        // The session keeps its delegate until it is told to end.
        session?.finishTasksAndInvalidate()
        session = nil
    }
}

/// Downloads into a file and uploads from one, without holding it in memory.
@objc(UxideTransfers)
final class UxideTransfers: NSObject {
    private struct Header: Decodable {
        let name: String
        let value: String

        init(from decoder: Decoder) throws {
            var pair = try decoder.unkeyedContainer()
            name = try pair.decode(String.self)
            value = try pair.decode(String.self)
        }
    }

    private struct Headers: Decodable { let headers: [Header] }

    private func request(_ call: UxideCall) -> URLRequest? {
        guard let url = URL(string: call.string("url")) else {
            call.reply(["error": "Not a valid address: \(call.string("url"))"])
            return nil
        }
        var request = URLRequest(url: url)
        request.httpMethod = call.string("method")
        for header in (try? call.decode(Headers.self))?.headers ?? [] {
            request.setValue(header.value, forHTTPHeaderField: header.name)
        }
        return request
    }

    @objc func download(_ call: UxideCall) {
        guard let request = request(call) else { return }
        FileTransfer(call).start { $0.downloadTask(with: request) }
    }

    @objc func upload(_ call: UxideCall) {
        guard let request = request(call) else { return }
        guard let file = URL(string: call.string("file")), file.isFileURL else {
            return call.reply(["error": "The file is not there any more"])
        }
        FileTransfer(call).start { $0.uploadTask(with: request, fromFile: file) }
    }
}

private final class FileTransfer: NSObject, URLSessionDownloadDelegate, URLSessionDataDelegate {
    private struct Amount: Encodable {
        let bytes: Int64
        let total: Int64?
    }

    private struct Loaded: Encodable {
        let url: String
        let name: String
        let mime: String
        let size: Int64
    }

    private struct Answer: Encodable {
        let status: Int
        let body: String
    }

    private let call: UxideCall
    private var session: URLSession?
    private var body = Data()
    private var isOver = false
    private var lastReport = Date.distantPast

    init(_ call: UxideCall) { self.call = call }

    func start(_ task: (URLSession) -> URLSessionTask) {
        let session = URLSession(configuration: .default, delegate: self, delegateQueue: .main)
        self.session = session
        call.onCancel { [weak self] in
            self?.isOver = true
            self?.session?.invalidateAndCancel()
        }
        task(session).resume()
    }

    private func finish<T: Encodable>(_ value: T) {
        guard !isOver else { return }
        isOver = true
        call.reply(value)
        session?.finishTasksAndInvalidate()
    }

    private func report(_ bytes: Int64, of total: Int64) {
        // Ten times a second is enough for a progress bar.
        guard !isOver, bytes == total || Date().timeIntervalSince(lastReport) > 0.1 else { return }
        lastReport = Date()
        call.reply(Amount(bytes: bytes, total: total > 0 ? total : nil))
    }

    func urlSession(
        _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData new: Int64,
        totalBytesWritten bytes: Int64, totalBytesExpectedToWrite total: Int64
    ) { report(bytes, of: total) }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, didSendBodyData new: Int64,
        totalBytesSent bytes: Int64, totalBytesExpectedToSend total: Int64
    ) { report(bytes, of: total) }

    /// The file is gone when this returns, so it is moved at once.
    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo place: URL) {
        let answer = downloadTask.response as? HTTPURLResponse
        let status = answer?.statusCode ?? 200
        guard (200..<300).contains(status) else { return finish(Answer(status: status, body: "")) }
        do {
            let caches = try FileManager.default.url(for: .cachesDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            let folder = caches.appendingPathComponent("uxide").appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let file = folder.appendingPathComponent(call.string("name"))
            try FileManager.default.moveItem(at: place, to: file)
            let size = try FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber
            finish(["file": Loaded(
                url: file.absoluteString, name: call.string("name"), mime: answer?.mimeType ?? "", size: size?.int64Value ?? 0
            )])
        } catch {
            finish(["error": error.localizedDescription])
        }
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) { body.append(data) }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if let error { return finish(["error": error.localizedDescription]) }
        let status = (task.response as? HTTPURLResponse)?.statusCode ?? 200
        finish(Answer(status: status, body: String(decoding: body, as: UTF8.self)))
    }
}
