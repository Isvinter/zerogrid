import Foundation

/// The texts of the energy of a tour and of the body data, in the German of
/// Base (`energy.*`, `body.sync.*`, `error.body_*` in
/// `apps/base/ui/src/i18n/de.ts`, composed as `energyLine`, `sectionEnergy`
/// and `syncLine` in `apps/base/ui/src/body-logic.ts` do). The core computes
/// and rounds every number; this only picks words and writes the number.
enum EnergyTexts {
    /// Rounded kcal below this show as "unter 10 kcal": the core rounds to 10, so this is a 0.
    private static let leastKcal = 10.0

    /// The line "Energie" of a tour: "ca. 410 kcal · 1.720 kJ" and below it what
    /// the number means; a state without a number ("Körperdaten fehlen", "wird
    /// berechnet", "nicht berechenbar"); `nil` where the tour has no such line
    /// (no model, not counted, any status this app does not know). A missing
    /// or non-finite number never shows as 0, a tiny one as "unter 10 kcal".
    static func line(_ energy: TourEnergyInfo) -> (main: String, sub: String?)? {
        switch energy.status {
        case "no_body": return ("Körperdaten fehlen", nil)
        case "waiting": return ("wird berechnet", nil)
        case "unavailable": return ("nicht berechenbar", nil)
        case "value": break
        default: return nil
        }
        guard let netKcal = finite(energy.netKcal), let netKj = finite(energy.netKj) else {
            return ("wird berechnet", nil)
        }
        var parts = ["zusätzlich zum Grundumsatz"]
        if let gross = finite(energy.grossKcal) {
            parts.append(gross < leastKcal ? "gesamt unter 10 kcal" : "gesamt ca. \(number(gross)) kcal")
        }
        if energy.partial { parts.append("ohne Abschnitte ohne Angabe") }
        let main = netKcal < leastKcal ? "unter 10 kcal" : "ca. \(number(netKcal)) kcal · \(number(netKj)) kJ"
        return (main, parts.joined(separator: " · "))
    }

    /// The net kcal of one section: "ca. 120 kcal" or "unter 10 kcal"; `nil` for a rest or a section without a
    /// (finite) value.
    static func section(_ kcal: Double?) -> String? {
        guard let kcal = finite(kcal) else { return nil }
        return kcal < leastKcal ? "unter 10 kcal" : "ca. \(number(kcal)) kcal"
    }

    /// A number that is no number (NaN, infinite) counts as missing.
    private static func finite(_ value: Double?) -> Double? {
        value.flatMap { $0.isFinite ? $0 : nil }
    }

    /// A whole number with a point between the thousands ("1.720"), whatever
    /// the language of the device is.
    static func number(_ value: Double) -> String {
        guard value.isFinite else { return "0" }
        let digits = String(Int64(min(abs(value), 1e15).rounded()))
        var grouped = ""
        for (index, digit) in digits.enumerated() {
            if index > 0, (digits.count - index) % 3 == 0 { grouped.append(".") }
            grouped.append(digit)
        }
        return value < 0 && grouped != "0" ? "-" + grouped : grouped
    }

    /// The state line of the body data; `asksPassword`: the button "Passwort eingeben" belongs to it.
    static func sync(_ sync: String) -> (text: String, asksPassword: Bool) {
        switch sync {
        case "ready": ("Verschlüsselt auf dem Server · auf diesem Gerät lesbar", false)
        case "needs_password": ("Passwort nötig, um mit dem Server abzugleichen", true)
        case "unreadable":
            ("Die Körperdaten auf dem Server sind mit einem früheren Passwort verschlüsselt. "
                + "Öffne ein Gerät, das sie noch hat, oder trage sie hier neu ein.", false)
        default: ("Nur auf diesem Gerät", false)
        }
    }

    /// The text of an error about body data or extra load (a range, never the input); every other error is
    /// the account's to word.
    static func error(_ error: Error, account: String = "") -> String {
        if case CoreError.Failed(let code, _) = error {
            switch code {
            case "body_birth_year": return "Das Geburtsjahr muss zwischen 1900 und diesem Jahr liegen."
            case "body_height": return "Die Größe muss zwischen 80 und 250 cm liegen."
            case "body_weight": return "Das Gewicht muss zwischen 20 und 300 kg liegen."
            case "body_bike": return "Das Radgewicht muss zwischen 0 und 50 kg liegen."
            case "body_extra_load": return "Das Zusatzgewicht muss zwischen 0 und 100 kg liegen."
            case "body_damaged":
                return "Die Körperdaten auf diesem iPhone lassen sich nicht lesen. Sie bleiben, wie sie sind."
            default: break
            }
        }
        return AccountTexts.error(error, account: account)
    }
}
