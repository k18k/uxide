// For: UxidePatches
import CryptoKit
import Foundation

@objc(UxidePatches)
final class UxidePatches: NSObject {
    private struct Sealed: Decodable { let text: String, signatures, keys: [String] }

    @objc func fit(_ call: UxideCall) {
        guard let sealed = try? call.decode(Sealed.self) else { return call.reply(false) }
        let keys = sealed.keys.compactMap { Data(base64Encoded: $0) }.compactMap { try? P256.Signing.PublicKey(derRepresentation: $0) }
        let signatures = sealed.signatures.compactMap { Data(base64Encoded: $0) }
            .compactMap { try? P256.Signing.ECDSASignature(derRepresentation: $0) }
        let text = Data(sealed.text.utf8)
        call.reply(keys.contains { key in signatures.contains { key.isValidSignature($0, for: text) } })
    }

    @objc func hash(_ call: UxideCall) {
        guard let file = FileManager.default.contents(atPath: call.string("file")) else { return call.reply("") }
        call.reply(SHA256.hash(data: file).map { String(format: "%02x", $0) }.joined())
    }
}
