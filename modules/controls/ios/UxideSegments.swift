// For: UxideSegments
import UIKit

@objc(UxideSegments)
final class UxideSegments: UISegmentedControl {
    private struct Data: Decodable { let titles: [String]; let picked: Int?; let placeholder: String; let disabled: Bool }

    @objc var onEvent: ((String) -> Void)?
    private var titles: [String] = []

    @objc var data = "" {
        didSet {
            guard let data = try? JSONDecoder().decode(Data.self, from: Foundation.Data(data.utf8)) else { return }
            if titles != data.titles {
                titles = data.titles
                removeAllSegments()
                for (index, title) in titles.enumerated() { insertSegment(withTitle: title, at: index, animated: false) }
            }
            selectedSegmentIndex = data.picked ?? UISegmentedControl.noSegment
            isEnabled = !data.disabled
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        apportionsSegmentWidthsByContent = true
        addTarget(self, action: #selector(picked), for: .valueChanged)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not made from a file") }

    @objc private func picked() { onEvent?("{\"picked\":\(selectedSegmentIndex)}") }
}
