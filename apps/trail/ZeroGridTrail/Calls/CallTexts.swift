import Foundation

/// The texts of voice calls, in the German of Base (`callLine` in
/// `apps/base/ui/src/messages-logic.ts`). The server writes one message per call;
/// this only picks its words.
enum CallTexts {
    private static let call = "Anruf"
    private static let missed = "Verpasster Anruf"
    private static let declined = "Anruf abgelehnt"

    /// The line of a call in a conversation, with the time behind: "Anruf · 4:32 min · 14:30".
    /// An own one reads as the caller sees it (`fromMe`); nil for any other message.
    static func note(_ message: MessageInfo, calendar: Calendar) -> String? {
        guard case .call(let outcome, let durationS)? = message.attachment else { return nil }
        let line = line(outcome, durationS: durationS, fromMe: message.fromMe)
        return "\(line) · \(MessageTexts.time(message.sentAtMs, calendar: calendar))"
    }

    /// "4:32", from an hour on "1:04:32".
    static func clock(_ seconds: Int) -> String {
        let hours = seconds / 3600
        let rest = String(format: "%02d", seconds % 60)
        guard hours > 0 else { return "\(seconds / 60):\(rest)" }
        return "\(hours):\(String(format: "%02d", seconds / 60 % 60)):\(rest)"
    }

    /// `outcome` as the core names it; one this version does not know is just a call.
    private static func line(_ outcome: String, durationS: UInt32?, fromMe: Bool) -> String {
        switch outcome {
        case "answered":
            guard let durationS else { return call }
            return "\(call) · \(clock(Int(durationS))) \(durationS < 3600 ? "min" : "h")"
        case "no_answer", "cancelled", "busy":
            return fromMe ? "\(call) · nicht angenommen" : missed
        case "declined":
            return fromMe ? "\(call) · abgelehnt" : declined
        case "failed":
            return "\(call) · fehlgeschlagen"
        default:
            return call
        }
    }
}
