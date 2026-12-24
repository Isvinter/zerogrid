import Foundation

/// The messages of one day, in the order the core gave them, under their day label.
struct MessageDay: Equatable {
    let label: String
    let messages: [MessageInfo]
}

/// The texts of the messages, in the German of Base (`messages.*` in
/// `apps/base/ui/src/i18n/de.ts`, composed as `apps/base/ui/src/messages-logic.ts`
/// does), and the pure rules of how they are shown. The core holds every
/// message and state; this only picks words, formats and groups. A message's
/// text stays a plain `String`: nothing in it is read as Markdown or a link.
enum MessageTexts {
    static let title = "Nachrichten"
    static let newMessage = "Neue Nachricht"
    static let pickTitle = "An wen möchtest du schreiben?"
    static let placeholder = "Nachricht …"
    static let send = "Senden"
    /// Put before the preview of one's own last message.
    static let you = "Du: "
    /// A contact without a name.
    static let unknown = "Unbekannt"
    static let notSent = "Nicht gesendet"
    static let noRecipient = "Empfänger nicht erreichbar"
    static let retry = "Erneut versuchen"
    /// Removes a message that was not sent.
    static let remove = "Löschen"
    static let pending = "Wartet auf den Server"
    static let delete = "Bei mir löschen"
    static let deleteConfirm = "Diese Nachricht bei dir löschen? Beim anderen bleibt sie."
    static let clear = "Unterhaltung leeren"
    static let clearConfirm = "Alle Nachrichten dieser Unterhaltung bei dir löschen? Beim anderen bleiben sie."
    /// The other account was removed at the server.
    static let gone = "Dieses Konto gibt es am Server nicht mehr."
    static let today = "Heute"
    static let yesterday = "Gestern"
    static let empty =
        "Noch keine Nachrichten. Wähle „Neue Nachricht“, um jemandem an deinem Server zu schreiben."
    static let noContacts = "An deinem Server ist noch kein weiteres Konto."
    static let allTalking = "Mit allen Konten an deinem Server hast du schon ein Gespräch."
    static let signedOut = "Melde dich an einem Server an, um Nachrichten zu schreiben."
    static let toAccount = "Zum Konto"
    static let done = "Fertig"
    static let cancel = "Abbrechen"
    /// The label of the menu "⋯" of a conversation (Base's `action.more`).
    static let more = "Weitere Aktionen"
    /// The core refused a text (`message_text`).
    static let textError = "Die Nachricht ist leer oder länger als 4000 Zeichen."

    /// At most this many characters of a last text in the list of conversations.
    private static let previewMax = 60

    /// "Heute", "Gestern" by the calendar day of `calendar` (its time zone),
    /// else the date as Trail writes days elsewhere: "12.03.2026".
    static func dayLabel(_ ms: Int64, now: Date, calendar: Calendar) -> String {
        let date = self.date(ms)
        if calendar.isDate(date, inSameDayAs: now) { return today }
        if let before = calendar.date(byAdding: .day, value: -1, to: now),
           calendar.isDate(date, inSameDayAs: before) {
            return yesterday
        }
        return self.date(ms, calendar: calendar)
    }

    /// "12.03.2026" in the time zone of `calendar`.
    static func date(_ ms: Int64, calendar: Calendar) -> String {
        format(date(ms), "dd.MM.yyyy", calendar: calendar)
    }

    /// "14:02" in the time zone of `calendar`.
    static func time(_ ms: Int64, calendar: Calendar) -> String {
        format(date(ms), "HH:mm", calendar: calendar)
    }

    /// Neighbouring messages of one day together; the order of the input stays,
    /// a new day begins where the day label changes.
    static func days(_ messages: [MessageInfo], now: Date, calendar: Calendar) -> [MessageDay] {
        var labels: [String] = []
        var groups: [[MessageInfo]] = []
        for message in messages {
            let label = dayLabel(message.sentAtMs, now: now, calendar: calendar)
            if labels.last == label {
                groups[groups.count - 1].append(message)
            } else {
                labels.append(label)
                groups.append([message])
            }
        }
        return zip(labels, groups).map { MessageDay(label: $0, messages: $1) }
    }

    /// The first line of the last text, cut after 60 characters (whole
    /// characters, so an emoji is never split) with "…", without a text what the
    /// message carries; "Du: " before one's own.
    static func preview(_ chat: ChatInfo) -> String {
        guard chat.lastFromMe else { return last(chat) }
        // Who did not reach the other one did not miss a call.
        if chat.lastText.isEmpty && chat.lastAttachment == "call_missed" { return you + AttachmentWords.call }
        return you + last(chat)
    }

    /// The time of a conversation in the list: the clock today, else the day label.
    static func listTime(_ ms: Int64, now: Date, calendar: Calendar) -> String {
        let label = dayLabel(ms, now: now, calendar: calendar)
        return label == today ? time(ms, calendar: calendar) : label
    }

    /// The counter of unread messages: nothing for 0, the number up to 99, then "99+".
    static func badge(_ unread: UInt32) -> String {
        if unread == 0 { return "" }
        return unread > 99 ? "99+" : String(unread)
    }

    /// A contact's name; "Unbekannt" for an empty one.
    static func name(_ name: String) -> String {
        name.isEmpty ? unknown : name
    }

    /// The listed contacts one has no conversation with yet, in the order of the core.
    static func pickable(contacts: [MessageContact], chats: [ChatInfo]) -> [MessageContact] {
        let talking = Set(chats.map(\.peer))
        return contacts.filter { $0.listed && !talking.contains($0.id) }
    }

    /// Whether one can write to `peer`: it is a listed contact.
    static func canWrite(peer: String, contacts: [MessageContact]) -> Bool {
        contacts.contains { $0.id == peer && $0.listed }
    }

    /// The line under a message that was not sent, with the reason the core gave.
    static func failed(_ reason: String) -> String {
        reason == "no_recipient" ? "\(notSent) – \(noRecipient)" : notSent
    }

    /// Whether the conversation scrolls to its end after a change: only for new
    /// content (the last message is another one than before), and then if it was
    /// at the end already or the last message is one's own. A deletion or a
    /// message going from waiting to sent keeps the place.
    static func follows(atEnd: Bool, lastFromMe: Bool, lastChanged: Bool) -> Bool {
        lastChanged && (atEnd || lastFromMe)
    }

    /// The text of a notice of a new message: "Anna: Bin am Parkplatz".
    static func hint(_ chat: ChatInfo) -> String {
        "\(name(chat.name)): \(last(chat))"
    }

    /// The text of an error of the messages; for any other code the core's own message.
    static func error(_ error: Error) -> String {
        guard case CoreError.Failed(let code, _) = error else { return describe(error) }
        switch code {
        case "message_text": return textError
        case "no_such_contact": return gone
        case "not_signed_in": return signedOut
        case "attachment_too_large": return tooLarge
        case "attachment_not_here": return fileMissing
        case "attachment_damaged": return damaged
        case "not_a_takeover": return notATakeover
        case "not_a_picture": return notAPicture
        default: return describe(error)
        }
    }

    /// What a conversation ends with: the last text or else the word for its attachment.
    private static func last(_ chat: ChatInfo) -> String {
        guard chat.lastText.isEmpty, let kind = chat.lastAttachment else { return cut(chat.lastText) }
        return word(kind)
    }

    /// The first line of `text`, cut after `previewMax` characters with "…".
    private static func cut(_ text: String) -> String {
        let line = text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).first ?? ""
        return line.count > previewMax ? String(line.prefix(previewMax)) + "…" : String(line)
    }

    private static func date(_ ms: Int64) -> Date {
        Date(timeIntervalSince1970: Double(ms) / 1000)
    }

    private static func format(_ date: Date, _ pattern: String, calendar: Calendar) -> String {
        formatters.formatter(pattern, calendar.timeZone).string(from: date)
    }

    /// One formatter per pattern and time zone, made once: the conversation
    /// formats every message on each drawing.
    private static let formatters = MessageFormatters()
}

/// The formatters of `MessageTexts`, kept per pattern and time zone. A formatter
/// is only set up here; formatting with it from several threads is safe.
private final class MessageFormatters: @unchecked Sendable {
    private struct Key: Hashable {
        let pattern: String
        let timeZone: TimeZone
    }

    private let lock = NSLock()
    private var kept: [Key: DateFormatter] = [:]

    func formatter(_ pattern: String, _ timeZone: TimeZone) -> DateFormatter {
        let key = Key(pattern: pattern, timeZone: timeZone)
        return lock.withLock {
            if let formatter = kept[key] { return formatter }
            let formatter = DateFormatter()
            formatter.locale = Locale(identifier: "de_DE")
            // The days are told apart in the caller's calendar; the digits are always Gregorian.
            formatter.calendar = Calendar(identifier: .gregorian)
            formatter.timeZone = timeZone
            formatter.dateFormat = pattern
            kept[key] = formatter
            return formatter
        }
    }
}
