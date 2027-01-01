// For: UxideWaking UxideRinging UxidePressed
// Shared by `Notifications::on_wake` and the calls of ../../ringing.
import Foundation

extension UxideShared {
    /// Lets the Rust code look at something, also when the app has no screen. On the main thread.
    static func wake(_ kind: String, _ message: [String: Any], done: @escaping ([String: Any]) -> Void) {
        let json = (try? JSONSerialization.data(withJSONObject: message)) ?? Data()
        let waiting = Unmanaged.passRetained(Waiting(done)).toOpaque()
        (kind + "\n" + String(decoding: json, as: UTF8.self)).withCString { text in
            uxide_wake(text, waiting) { waiting, answer in
                guard let waiting, let answer else { return }
                let json = Data(String(cString: answer).utf8)
                let said = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any]
                Unmanaged<Waiting>.fromOpaque(waiting).takeRetainedValue().done(said ?? [:])
            }
        }
    }

    private final class Waiting {
        let done: ([String: Any]) -> Void
        init(_ done: @escaping ([String: Any]) -> Void) { self.done = done }
    }
}
