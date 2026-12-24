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

    // MARK: The page of a call

    /// Who calls, as long as only the push is known.
    static let unknown = "ZeroGrid"
    static let noNetwork = "Kein Netz – Anruf nicht möglich"
    static let running = "Du bist schon in einem Anruf"
    static let reconnecting = "Verbindung wird wiederhergestellt …"
    static let mute = "Stumm"
    static let speaker = "Lautsprecher"
    static let hangup = "Auflegen"
    static let answer = "Annehmen"
    static let decline = "Ablehnen"
    static let minimize = "Anruf verkleinern"
    static let settings = "Einstellungen"
    /// What a tap on the bar does.
    static let openHint = "Öffnet den Anruf"
    private static let unsupported = "Dieser Server kann keine Anrufe"
    private static let noServer = "Server nicht erreichbar"

    static func callLabel(_ name: String) -> String { "\(name) anrufen" }
    static func with(_ name: String) -> String { "Gespräch mit \(name)" }
    static func noMicrophone(_ name: String) -> String { "Kein Zugriff auf das Mikrofon: \(name) hört dich nicht." }

    /// How long a call lasts. Asked when a second is full, so a hair less counts as that second.
    static func lasting(since: Date, now: Date) -> String {
        clock(max(0, Int(now.timeIntervalSince(since) + 0.05)))
    }

    /// Where a call stands; nil while the page shows how long it lasts.
    static func state(_ phase: CallPhaseInfo) -> String? {
        switch phase {
        case .calling: return "Ruft an …"
        case .ringing: return "Klingelt …"
        case .incoming: return "Ruft dich an …"
        case .connecting: return "Verbindet …"
        case .talking, .reconnecting: return nil
        case .over(let reason): return end(reason)
        }
    }

    /// Why a call is over, by the core's word for it.
    static func end(_ reason: String) -> String {
        switch reason {
        case "busy": return "Besetzt"
        case "declined": return "Abgelehnt"
        case "no_answer": return "Nicht angenommen"
        case "unavailable": return "Nicht erreichbar"
        case "no_server": return noServer
        case "failed": return "Verbindung abgebrochen"
        default: return "Beendet"
        }
    }

    /// Why no call began.
    static func startError(_ error: Error) -> String {
        guard case CoreError.Failed(let code, _) = error else { return noServer }
        switch code {
        case "calls_unsupported": return unsupported
        case "call_running": return running
        case "no_such_contact", "not_signed_in": return MessageTexts.error(error)
        default: return noServer
        }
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
