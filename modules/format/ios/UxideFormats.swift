// For: UxideFormats
// The native half of ../mod.rs.
import Foundation

@objc(UxideFormats)
final class UxideFormats: NSObject {
    private struct What: Decodable {
        let kind: String
        let locale: String
        let value: Double?
        let places: Int?
        let currency: String?
        let date: String?
        let time: String?
        let fields: String?
        let unit: String?
    }

    /// Making one takes long, and a list needs the same for every row.
    private var numbers: [String: NumberFormatter] = [:]
    private var dates: [String: DateFormatter] = [:]

    @objc func write(_ call: UxideCall) {
        do {
            call.reply(text(try call.decode([String: What].self)["what"]!))
        } catch {
            call.fail(error.localizedDescription)
        }
    }

    private func text(_ what: What) -> String {
        let locale = Locale(identifier: what.locale)
        switch what.kind {
        case "date": return date(what, locale)
        case "time": return time(what, locale)
        case "ago": return ago(Int(what.value ?? 0), what.unit ?? "", locale)
        case "compact": return compact(what.value ?? 0, what.currency, locale)
        default: return number(what, locale)
        }
    }

    private func number(_ what: What, _ locale: Locale) -> String {
        let key = "\(what.kind) \(what.locale) \(what.currency ?? "") \(what.places ?? -1)"
        let format = numbers[key] ?? {
            let format = NumberFormatter()
            format.locale = locale
            switch what.kind {
            case "percent": format.numberStyle = .percent
            case "currency":
                format.numberStyle = .currency
                format.currencyCode = what.currency
            default:
                format.numberStyle = .decimal
                format.maximumFractionDigits = what.places ?? 3
                format.minimumFractionDigits = what.places ?? 0
            }
            numbers[key] = format
            return format
        }()
        return format.string(from: NSNumber(value: what.value ?? 0)) ?? ""
    }

    private func compact(_ value: Double, _ currency: String?, _ locale: Locale) -> String {
        let short = { value.formatted(.number.notation(.compactName).locale(locale)) }
        guard let currency else { return short() }
        if #available(iOS 18, *) {
            let style = Decimal.FormatStyle.Currency(code: currency, locale: locale)
            return Decimal(value).formatted(style.notation(.compactName).precision(.significantDigits(1...3)))
        }
        return short() + " " + currency
    }

    private func ago(_ value: Int, _ unit: String, _ locale: Locale) -> String {
        let format = RelativeDateTimeFormatter()
        format.locale = locale
        // "Yesterday" and "now", but "1 week ago": the last week is another one.
        format.dateTimeStyle = ["day", "second"].contains(unit) ? .named : .numeric
        var time = DateComponents()
        switch unit {
        case "second": time.second = value
        case "minute": time.minute = value
        case "hour": time.hour = value
        case "day": time.day = value
        case "week": time.weekOfMonth = value
        case "month": time.month = value
        default: time.year = value
        }
        return format.localizedString(from: time)
    }

    private func dates(_ key: String, _ locale: Locale, _ set: (DateFormatter) -> Void) -> DateFormatter {
        if let known = dates[key] { return known }
        let format = DateFormatter()
        format.locale = locale
        format.calendar = Calendar(identifier: .gregorian)
        format.timeZone = TimeZone(identifier: "UTC")
        set(format)
        dates[key] = format
        return format
    }

    private func read(_ text: String, _ pattern: String) -> Date {
        dates(pattern, Locale(identifier: "en_US_POSIX")) { $0.dateFormat = pattern }.date(from: text) ?? Date(timeIntervalSince1970: 0)
    }

    private func date(_ what: What, _ locale: Locale) -> String {
        let fields = what.fields ?? "yMMMd"
        let format = dates(what.locale + fields, locale) {
            if fields == "short" { $0.dateStyle = .short } else { $0.setLocalizedDateFormatFromTemplate(fields) }
        }
        return format.string(from: read(what.date ?? "", "yyyy-MM-dd"))
    }

    private func time(_ what: What, _ locale: Locale) -> String {
        // The style follows the switch for 24 hours in the settings.
        dates(what.locale + "time", locale) { $0.timeStyle = .short }.string(from: read(what.time ?? "", "HH:mm"))
    }
}
