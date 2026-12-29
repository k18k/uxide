// For: UxideStreams
// The native half of ../mod.rs.
import Foundation

/// Answers that go on and on, handed over as they arrive.
@objc(UxideStreams)
final class UxideStreams: NSObject {
    private struct Wanted: Decodable { let headers: [[String]] }

    @objc func open(_ call: UxideCall) {
        guard let url = URL(string: call.string("url")) else {
            return call.reply(["closed": "not a valid address: \(call.string("url"))"])
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = Data(call.string("body").utf8)
        for header in (try? call.decode(Wanted.self))?.headers ?? [] where header.count == 2 {
            request.setValue(header[1], forHTTPHeaderField: header[0])
        }
        StreamLine(call).start(request)
    }
}

/// One connection. Everything here happens on the main thread.
private final class StreamLine: NSObject, URLSessionDataDelegate {
    private struct Refused: Encodable {
        let refused: Int
        let body: String
    }

    private let call: UxideCall
    private var session: URLSession?
    /// What came after the last line break: it can end in the middle of a letter.
    private var rest = Data()
    private var refused: Int?

    init(_ call: UxideCall) { self.call = call }

    func start(_ request: URLRequest) {
        let settings = URLSessionConfiguration.default
        settings.urlCache = nil
        // The server says something at least every 15 seconds.
        settings.timeoutIntervalForRequest = 45
        settings.timeoutIntervalForResource = .greatestFiniteMagnitude
        let session = URLSession(configuration: settings, delegate: self, delegateQueue: .main)
        self.session = session
        call.onCancel { [weak self] in self?.close() }
        session.dataTask(with: request).resume()
    }

    func urlSession(
        _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
        completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
    ) {
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        if status == 200 { call.reply(["open": true]) } else { refused = status }
        completionHandler(.allow)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard self.session != nil else { return }
        rest.append(data)
        guard refused == nil, let end = rest.lastIndex(of: 0x0A) else { return }
        let lines = String(decoding: rest[...end], as: UTF8.self)
        rest = Data(rest[rest.index(after: end)...])
        call.reply(["text": lines])
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard self.session != nil else { return }
        close()
        if let refused, error == nil {
            call.reply(Refused(refused: refused, body: String(decoding: rest, as: UTF8.self)))
        } else {
            call.reply(["closed": error?.localizedDescription ?? "ended by the server"])
        }
    }

    private func close() {
        // The session keeps its delegate until it is told to end.
        session?.invalidateAndCancel()
        session = nil
    }
}
