// For: UxideContacts
import ContactsUI

@objc(UxideContacts)
final class UxideContacts: NSObject, CNContactPickerDelegate {
    private struct Picked: Encodable { let name, value: String }

    private var call: UxideCall?

    @objc func pickPhone(_ call: UxideCall) { pick(call, CNContactPhoneNumbersKey) }
    @objc func pickEmail(_ call: UxideCall) { pick(call, CNContactEmailAddressesKey) }

    private func pick(_ call: UxideCall, _ key: String) {
        self.call?.reply(Picked?.none)
        self.call = call
        let picker = CNContactPickerViewController()
        picker.displayedPropertyKeys = [key]
        picker.predicateForEnablingContact = NSPredicate(format: "\(key).@count > 0")
        // Always open the person, also with one number: the app gets a number, not a person.
        picker.predicateForSelectionOfContact = NSPredicate(value: false)
        picker.predicateForSelectionOfProperty = NSPredicate(format: "key == %@", key)
        picker.delegate = self
        call.show(picker)
    }

    private func answer(_ picked: Picked?) {
        call?.reply(picked)
        call = nil
    }

    func contactPickerDidCancel(_: CNContactPickerViewController) { answer(nil) }

    func contactPicker(_: CNContactPickerViewController, didSelect property: CNContactProperty) {
        let value = (property.value as? CNPhoneNumber)?.stringValue ?? property.value as? String ?? ""
        answer(Picked(name: CNContactFormatter.string(from: property.contact, style: .fullName) ?? "", value: value))
    }
}
