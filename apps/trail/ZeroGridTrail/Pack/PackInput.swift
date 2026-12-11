import Foundation

/// A typed field read: a value (which may be "nothing typed") or input that is
/// no number at all.
enum Parsed<T> {
    case value(T)
    case invalid
}

extension Parsed: Equatable where T: Equatable {}

/// Reads the number fields of the packing pages by the rule of Base
/// (`parseGrams`, `parseWhole` in `apps/base/ui/src/gear-logic.ts`): blanks at
/// the edge are dropped; empty → no value; one to nine digits 0–9 → that
/// number; anything else (comma, unit, sign, more digits) → invalid. Whether
/// the number is in range is the core's to say.
enum PackInput {
    /// Grams typed by hand: "" → `.value(nil)` (no weight), " 310 " → 310, "1,2" → invalid.
    static func grams(_ text: String) -> Parsed<UInt32?> {
        digits(text)
    }

    /// A whole number typed by hand, for count and elevation, by the same rule.
    static func whole(_ text: String) -> Parsed<UInt32?> {
        digits(text)
    }

    /// At most nine digits, as in Base: they always fit a `UInt32`.
    private static func digits(_ text: String) -> Parsed<UInt32?> {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return .value(nil) }
        guard trimmed.utf8.count <= 9, trimmed.utf8.allSatisfy({ (0x30...0x39).contains($0) }),
              let number = UInt32(trimmed) else { return .invalid }
        return .value(number)
    }
}
