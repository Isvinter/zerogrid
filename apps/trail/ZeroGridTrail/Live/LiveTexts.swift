import Foundation

/// The texts of the live position, the own one and those of others. The core
/// decides what is sent and when it ends; this only picks words. The ages and
/// their limits are those of Base (`apps/base/ui/src/live-logic.ts`). Names
/// come from others: they stay plain `String`s.
enum LiveTexts {
    static let title = "Live-Standort"
    static let send = "Live-Standort senden"
    static let stop = "Beenden"
    /// "Beenden" in full, for VoiceOver.
    static let stopLabel = "Live-Standort beenden"
    /// A tap on the words of the bar, for VoiceOver.
    static let changeHint = "Empfänger und Dauer ändern"
    /// The page that starts it.
    static let whom = "An wen?"
    static let howLong = "Wie lange?"
    static let whileLocked =
        "Dein iPhone ortet dich auch weiter, wenn es gesperrt ist, und braucht dann mehr Akku."
    /// Below the title of the way to that page.
    static let sendTo = "An einen oder mehrere Kontakte senden"
    /// The button at the name leads to the map.
    static let onMap = "Auf Karte"
    /// The sign at the name in the list, for VoiceOver.
    static let sends = "Sendet den Live-Standort"
    /// The words of the conversation for its begin and its end.
    static let started = "Live-Standort gestartet"
    static let ended = AttachmentWords.liveEnded
    /// Somebody sends, but nothing arrived yet.
    static let noPosition = "Noch keine Position"
    /// As `LocationService.blockedHint`.
    static let noPermission =
        "Ohne Standortzugriff kann Trail deinen Standort nicht senden. Bitte in den Einstellungen erlauben."

    /// From this age on a position is shown as an old one.
    private static let staleMinutes = 5

    static func duration(_ duration: LiveDuration) -> String {
        switch duration {
        case .hour: return "1 Stunde"
        case .fourHours: return "4 Stunden"
        case .untilOff: return "Bis ich ausschalte"
        }
    }

    // MARK: - The bar while it is sent

    /// The first line: "Du sendest deinen Standort an Anna".
    static func sending(to name: String) -> String {
        "Du sendest deinen Standort an \(MessageTexts.name(name))"
    }

    /// Who sees it besides the one named: "und 2 weitere"; nil if nobody does.
    static func others(recipients: Int) -> String? {
        switch recipients {
        case ...1: return nil
        case 2: return "und 1 weitere Person"
        default: return "und \(recipients - 1) weitere"
        }
    }

    /// Both in one: "Du sendest deinen Standort an Anna und 2 weitere".
    static func sentence(_ names: [String]) -> String {
        let first = sending(to: names.first ?? "")
        return others(recipients: names.count).map { "\(first) \($0)" } ?? first
    }

    /// "noch 47 min", a minute begun counts; without an end "bis du ausschaltest".
    static func remaining(_ untilMs: Int64?, now: Date) -> String {
        guard let untilMs else { return "bis du ausschaltest" }
        let left = Int((-seconds(since: untilMs, now: now) / 60).rounded(.up))
        return "noch \(span(max(1, left)))"
    }

    /// "zuletzt gemeldet vor 2 min".
    static func lastSent(_ ms: Int64?, now: Date) -> String {
        ms.map { "zuletzt gemeldet \(age($0, now: now))" } ?? "noch nicht gemeldet"
    }

    /// Why others do not see the newest position; nil while nothing is wrong.
    static func problem(_ info: LiveInfo, now: Date) -> String? {
        guard !info.problem.isEmpty else { return nil }
        let why = info.problem == "unreachable" ? "Kein Netz" : "Der Server nimmt deinen Standort nicht an"
        guard let sent = info.lastSentMs else { return "\(why) – deine Position ist noch nicht gemeldet" }
        let minutes = minutes(since: sent, now: now)
        return "\(why) – deine letzte Position ist \(minutes < 1 ? "unter 1 min" : span(minutes)) alt"
    }

    // MARK: - Positions

    /// "gerade eben", "vor 4 min", "vor 1 h 5 min"; one from the future (the clock was set) is new.
    static func age(_ atMs: Int64, now: Date) -> String {
        let minutes = minutes(since: atMs, now: now)
        return minutes < 1 ? "gerade eben" : "vor \(span(minutes))"
    }

    static func stale(_ atMs: Int64, now: Date) -> Bool {
        minutes(since: atMs, now: now) >= staleMinutes
    }

    /// "bis 15:30" in the time zone of `calendar`; without an end "bis zum Ausschalten".
    static func until(_ ms: Int64?, calendar: Calendar) -> String {
        ms.map { "bis \(MessageTexts.time($0, calendar: calendar))" } ?? "bis zum Ausschalten"
    }

    // MARK: - The conversation

    /// The line for the message that a live position begins or ends: "Kim: Live-Standort
    /// gestartet · 14:30, bis 15:30", "Du: Live-Standort beendet · 15:12"; nil for any other.
    static func note(_ message: MessageInfo, name: String, calendar: Calendar) -> String? {
        guard case .live(let begins, let untilMs, _)? = message.attachment else { return nil }
        let who = message.fromMe ? MessageTexts.you : "\(MessageTexts.name(name)): "
        let time = MessageTexts.time(message.sentAtMs, calendar: calendar)
        return begins
            ? "\(who)\(started) · \(time), \(until(untilMs, calendar: calendar))" : "\(who)\(ended) · \(time)"
    }

    /// The two lines of the button at the name of somebody who sends; `position` is nil
    /// while none has arrived: "Live-Standort · vor 2 min" …
    static func personTitle(_ position: LivePositionInfo?, now: Date) -> String {
        position.map { "\(title) · \(age($0.atMs, now: now))" } ?? title
    }

    /// … and "bis 15:30", "bis zum Ausschalten" or "Noch keine Position".
    static func personDetail(_ position: LivePositionInfo?, calendar: Calendar) -> String {
        position.map { until($0.untilMs, calendar: calendar) } ?? noPosition
    }

    /// The title of a person's card: "Kim · vor 4 min".
    static func person(_ position: LivePositionInfo, now: Date) -> String {
        "\(MessageTexts.name(position.name)) · \(age(position.atMs, now: now))"
    }

    /// How exact the position is, if known, and until when it is sent: "± 12 m · bis 15:30".
    static func facts(_ position: LivePositionInfo, calendar: Calendar) -> String {
        let until = until(position.untilMs, calendar: calendar)
        return position.accuracyM.map { "± \(Int($0.rounded())) m · \(until)" } ?? until
    }

    // MARK: - Ends and errors

    /// It ended with a start that was called off.
    static let stopped = "Dein Live-Standort ist beendet."

    /// Where the bar was, while the server does not know of the end.
    static let ending = "Beendet. Deine letzte Position ist noch sichtbar, bis wieder Netz da ist."

    /// What to say when it ended by itself, by the word of the core; nil if one
    /// asked for it or signed out.
    static func end(_ word: String) -> String? {
        switch word {
        case "over": return "Dein Live-Standort ist abgelaufen."
        case "silent":
            return "Dein Live-Standort ist beendet: 12 Stunden lang konnte nichts gesendet werden."
        case "elsewhere": return "Du sendest deinen Standort jetzt von einem anderen Gerät."
        case "no_recipient": return "Es ist niemand mehr da, der deinen Standort sehen kann."
        default: return nil
        }
    }

    /// The text of an error; nil if it only says that one called it off oneself.
    static func error(_ error: Error) -> String? {
        if case CoreError.Failed(let code, _) = error {
            switch code {
            case "live_cancelled": return nil
            case "live_unsupported":
                return "Der Server ist zu alt für den Live-Standort. Bitte den Server aktualisieren."
            case "not_signed_in": return "Melde dich an einem Server an, um deinen Standort zu senden."
            case "no_such_contact": return MessageTexts.gone
            default: break
            }
        }
        // What the server answers is said as for the account.
        return AccountTexts.error(error, account: "")
    }

    // MARK: - Helpers

    private static func seconds(since ms: Int64, now: Date) -> Double {
        now.timeIntervalSince1970 - Double(ms) / 1000
    }

    /// Whole minutes since `ms`.
    private static func minutes(since ms: Int64, now: Date) -> Int {
        Int((seconds(since: ms, now: now) / 60).rounded(.down))
    }

    /// "47 min", "1 h", "1 h 5 min".
    private static func span(_ minutes: Int) -> String {
        if minutes < 60 { return "\(minutes) min" }
        let rest = minutes % 60
        return rest == 0 ? "\(minutes / 60) h" : "\(minutes / 60) h \(rest) min"
    }
}
