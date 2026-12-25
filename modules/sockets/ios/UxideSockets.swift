// For: UxideSockets
// The native half of crates/uxide/src/network.rs.
import Foundation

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
        open[call.int("id")]?.send(.string(call.string("text")))
        call.reply()
    }

    @objc func sendBytes(_ call: UxideCall) {
        if let bytes = Data(base64Encoded: call.string("bytes")) { open[call.int("id")]?.send(.data(bytes)) }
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
                case .success(.data(let bytes)):
                    self.call.reply(["bytes": bytes.base64EncodedString()])
                    self.receive()
                case .success:
                    self.receive()
                case .failure(let error):
                    self.end(error.localizedDescription)
                }
            }
        }
    }

    func send(_ message: URLSessionWebSocketTask.Message) {
        // A failure shows up as the end of the connection too.
        task?.send(message) { _ in }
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
