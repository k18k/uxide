import Foundation

@objc(Printer)
final class Printer: NSObject {
    @objc func print(_ call: UxideCall) {
        let text = call.string("text")
        if text.isEmpty { return call.fail("nothing to print") }
        call.reply(text.count * call.int("copies"))
    }

    @objc func pages(_ call: UxideCall) {
        call.reply(1)
        call.reply(2)
    }
}
