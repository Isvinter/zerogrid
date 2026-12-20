import Foundation

/// Reads the number fields of the body data and the extra load by the rule of
/// Base (`parseKg`, `loadGrams`, `kgText`, `todayStartMs` in
/// `apps/base/ui/src/body-logic.ts`), except that a weight has at most one
/// decimal. Blanks at the edge are dropped; empty → no value; anything that is
/// no such number → invalid. Whether it is in range is the core's to say.
enum BodyInput {
    /// Kilograms typed by hand: "" → `.value(nil)`, "64,5" or "64.5" → 64.5, "70" → 70, "3,55" or "-1" → invalid.
    static func kg(_ text: String) -> Parsed<Double?> {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return .value(nil) }
        let bytes = Array(trimmed.utf8)
        guard bytes.count <= 8 else { return .invalid }
        let separators = bytes.indices.filter { bytes[$0] == 0x2C || bytes[$0] == 0x2E }
        guard separators.count <= 1 else { return .invalid }
        if let at = separators.first, at == 0 || at != bytes.count - 2 { return .invalid }
        guard bytes.enumerated().allSatisfy({ separators.contains($0.offset) || isDigit($0.element) }) else {
            return .invalid
        }
        guard let number = Double(trimmed.replacingOccurrences(of: ",", with: ".")) else { return .invalid }
        return .value(number)
    }

    /// The extra load typed in kg, as grams: "" → `.value(nil)`, a number → grams (the core checks the range).
    static func loadGrams(_ text: String) -> Parsed<UInt32?> {
        switch kg(text) {
        case .invalid: return .invalid
        case .value(nil): return .value(nil)
        case .value(let kg?):
            // The range is the core's to say; only a number that does not fit grams is invalid here.
            let grams = (kg * 1000).rounded()
            guard grams <= Double(UInt32.max) else { return .invalid }
            return .value(UInt32(grams))
        }
    }

    /// A whole number typed by hand (the year of birth): "" → `.value(nil)`, at most nine digits, else invalid.
    static func whole(_ text: String) -> Parsed<Int32?> {
        guard case .value(let digits) = digitsOnly(text) else { return .invalid }
        guard let digits else { return .value(nil) }
        return Int32(digits).map { .value($0) } ?? .invalid
    }

    /// A whole number of centimetres typed by hand: "" → `.value(nil)`, "178" → 178, "1,5" → invalid.
    static func cm(_ text: String) -> Parsed<Double?> {
        guard case .value(let digits) = digitsOnly(text) else { return .invalid }
        guard let digits else { return .value(nil) }
        return Double(digits).map { .value($0) } ?? .invalid
    }

    /// Kilograms as typed into a field: one decimal with a comma, none if it is 0 ("3", "64,5").
    static func kgText(_ kg: Double) -> String {
        guard kg.isFinite else { return "" }
        // A negative weight writes as 0; a huge one is held to what Int64 can count.
        let tenths = Int64((min(max(kg, 0), 1e12) * 10).rounded())
        let rest = tenths % 10
        return rest == 0 ? String(tenths / 10) : "\(tenths / 10),\(rest)"
    }

    /// The extra load of a tour in a field, in kg: `nil` and 0 → empty.
    static func loadText(_ grams: UInt32?) -> String {
        guard let grams, grams > 0 else { return "" }
        return kgText(Double(grams) / 1000)
    }

    /// The start of the local day of `now`: the day a changed weight is valid from.
    static func todayStartMs(_ now: Date, calendar: Calendar) -> Int64 {
        Int64((calendar.startOfDay(for: now).timeIntervalSince1970 * 1000).rounded())
    }

    private static func isDigit(_ byte: UInt8) -> Bool { (0x30...0x39).contains(byte) }

    /// Up to nine digits, trimmed: the digits, `nil` for empty, invalid otherwise.
    private static func digitsOnly(_ text: String) -> Parsed<String?> {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return .value(nil) }
        guard trimmed.utf8.count <= 9, trimmed.utf8.allSatisfy(isDigit) else { return .invalid }
        return .value(trimmed)
    }
}
