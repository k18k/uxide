// For: UxideDates
// The native half of ../mod.rs.
import UIKit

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
        #if targetEnvironment(macCatalyst)
        // UIKit has no wheels on a Mac and ends an app that wants them.
        picker.preferredDatePickerStyle = mode == .time ? .compact : .inline
        #else
        picker.preferredDatePickerStyle = mode == .time ? .wheels : .inline
        #endif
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
