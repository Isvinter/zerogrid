import Foundation

/// The field of a gear or module form (or of the count when adding to a
/// packing list) that an input error of the core belongs to.
enum PackField: Equatable {
    case name
    case weight
    case count
    case elevation
    /// The gear picked for a module, as a whole.
    case items
}

/// The texts of the packing pages, in the German of Base (`gear.*`, `pack.*`,
/// `error.pack_*` in `apps/base/ui/src/i18n/de.ts`, composed as
/// `apps/base/ui/src/pack-list.ts` and `gear-modules.ts` do). The core computes
/// every number, order and state; this only picks words and formats.
enum PackTexts {
    /// The categories of gear, in the order of Base (`GEAR_CATEGORIES`).
    static let categories: [(id: String, name: String)] = [
        ("clothing", "Bekleidung"),
        ("shoes", "Schuhe"),
        ("safety", "Schutz & Sicherheit"),
        ("sport_gear", "Sportgerät"),
        ("tools", "Werkzeug & Ersatzteile"),
        ("tech", "Technik"),
        ("overnight", "Übernachtung"),
        ("food", "Verpflegung"),
        ("other", "Sonstiges"),
    ]

    /// The sports a module or a packing list can name, in the order of Base (`PACK_SPORTS`).
    static let sports: [(id: String, name: String)] = [
        ("road_bike", "Rennrad"),
        ("trekking", "Trekkingrad"),
        ("mtb", "MTB"),
        ("longboard", "Longboard"),
        ("hike", "Wandern"),
        ("ski_tour", "Skitour"),
    ]

    /// The duration condition of a module.
    static let durations: [(id: String, name: String)] = [
        ("any", "egal"),
        ("multi_day", "Mehrtagestour"),
        ("tent", "Mehrtagestour mit Zelt"),
    ]

    /// The length of the tour a packing list is for.
    static let lengths: [(id: String, name: String)] = [
        ("day", "Tagestour"),
        ("multi_day", "Mehrtagestour"),
        ("multi_day_tent", "Mehrtagestour mit Zelt"),
    ]

    static let byHand = "von Hand"
    static let noWeight = "–"
    static let reset = "Haken zurücksetzen"
    static let deleteList = "Packliste entfernen"
    static let alwaysHint = "Ohne Bedingung ist das Modul in jeder Packliste dabei."
    static let unreadable =
        "Diese Packliste wurde mit einer neueren Version angelegt oder ist beschädigt. Sie lässt sich hier nur entfernen."
    static let gearDeletedElsewhere = "Dieser Gegenstand wurde auf einem anderen Gerät gelöscht."
    static let moduleDeletedElsewhere = "Dieses Modul wurde auf einem anderen Gerät gelöscht."

    /// What an empty page explains, and where it leads.
    static let gearEmpty = "Noch keine Ausrüstung. Lege hier deine Gegenstände an, mit Kategorie und – wenn du magst –"
        + " Gewicht. Aus ihnen stellst du danach Module zusammen, zum Beispiel ‚MTB‘ oder ‚Zelt‘."
    static let modulesEmpty =
        "Noch keine Module. Ein Modul ist eine Auswahl deiner Gegenstände mit der Angabe, wann sie mitkommt."
    static let modulesNeedGear = "Lege zuerst Gegenstände an."
    static let listIntro = "Für eine Packliste brauchst du Ausrüstung und Module. Lege zuerst deine Gegenstände an"
        + " und stelle daraus Module zusammen, zum Beispiel ‚MTB‘ oder ‚Zelt‘."
    static let listIntroButton = "Zur Ausrüstung"
    static let listEmpty =
        "Für diese Angaben greift kein Modul. Hake oben ein Modul an oder nimm unten Gegenstände dazu."

    /// At most this many names of gear without a weight before "und n weitere".
    private static let missingNames = 3

    /// The name of a category; an id this app does not know as it is.
    static func category(_ id: String) -> String {
        categories.first { $0.id == id }?.name ?? id
    }

    /// The name of a sport; an id this app does not know as it is.
    static func sport(_ id: String) -> String {
        sports.first { $0.id == id }?.name ?? id
    }

    /// "310 g" below 1 kg, else "7,4 kg" with one decimal, rounded half up in
    /// whole grams, without a thousands dot: `weight()` of Base. Written out
    /// by hand, so that it does not depend on a `NumberFormatter`.
    static func weight(_ grams: UInt64) -> String {
        if grams < 1000 { return "\(grams) g" }
        // `grams + 50` could overflow; this cannot.
        let tenths = grams / 100 + (grams % 100 >= 50 ? 1 : 0)
        return "\(tenths / 10),\(tenths % 10) kg"
    }

    /// The weight of an item of a packing list: its weight times its count; "–" without a weight.
    static func itemWeight(_ item: PackItem) -> String {
        guard let grams = item.weightG else { return noWeight }
        return weight(UInt64(grams) * UInt64(item.count))
    }

    /// "2 × Schlauch", the name alone for one piece.
    static func title(_ item: PackItem) -> String {
        item.count > 1 ? "\(item.count) × \(item.name)" : item.name
    }

    /// Why an item is in the list: its modules, then "von Hand"; "" for none.
    static func sources(_ item: PackItem) -> String {
        (item.byHand ? item.sources + [byHand] : item.sources).joined(separator: ", ")
    }

    /// "Rucksack 7,4 kg · gesamt 9,1 kg"; one value if both are the same.
    static func summary(_ weight: PackWeight) -> String {
        if weight.packG == weight.totalG { return self.weight(weight.totalG) }
        return "Rucksack \(self.weight(weight.packG)) · gesamt \(self.weight(weight.totalG))"
    }

    /// "ohne: a, b, c und 5 weitere": the gear without a weight, at most three
    /// names; nil if every piece has a weight.
    static func missing(_ weight: PackWeight) -> String? {
        if weight.missing.isEmpty { return nil }
        let names = weight.missing.prefix(missingNames).joined(separator: ", ")
        let more = weight.missing.count - min(weight.missing.count, missingNames)
        return more > 0 ? "ohne: \(names) und \(more) weitere" : "ohne: \(names)"
    }

    /// "3 von 28 gepackt".
    static func progress(packed: UInt32, total: UInt32) -> String {
        "\(packed) von \(total) gepackt"
    }

    /// "1 Gegenstand", "3 Gegenstände": the pieces of a module.
    static func pieces(_ count: UInt32) -> String {
        count == 1 ? "1 Gegenstand" : "\(count) Gegenstände"
    }

    /// The conditions of a module as one line, in the fixed order of Base
    /// (`conditionParts`): sports, duration, elevation; "nur von Hand" alone;
    /// none → "immer". "MTB · mit Zelt · ab 2000 m".
    static func conditions(_ module: PackModule) -> String {
        if module.manualOnly { return "nur von Hand" }
        var parts = sports.filter { module.sports.contains($0.id) }.map(\.name)
        if module.duration == "multi_day" { parts.append("Mehrtagestour") }
        if module.duration == "tent" { parts.append("mit Zelt") }
        if let metres = module.minEleM { parts.append("ab \(metres) m") }
        return parts.isEmpty ? "immer" : parts.joined(separator: " · ")
    }

    /// "Alle 5 Haken entfernen?"
    static func resetQuestion(_ packed: UInt32) -> String {
        "Alle \(packed) Haken entfernen?"
    }

    /// Asked before the packing list of the route `route` (its name) is removed.
    static func deleteListQuestion(route: String) -> String {
        "Die Packliste von ‚\(route)‘ entfernen? Deine Angaben und Haken gehen verloren, die Route bleibt."
    }

    /// Asked before a piece of gear is deleted, with the modules it leaves.
    static func deleteGearQuestion(_ gear: PackGear) -> String {
        let question = "‚\(gear.name)‘ löschen?"
        switch gear.modules {
        case 0: return question
        case 1: return "\(question) Er steht in 1 Modul und verschwindet dort."
        default: return "\(question) Er steht in \(gear.modules) Modulen und verschwindet dort."
        }
    }

    /// Asked before the module `name` is deleted.
    static func deleteModuleQuestion(_ name: String) -> String {
        "Modul ‚\(name)‘ löschen? Die Gegenstände bleiben in der Ausrüstung."
    }

    /// The input error of the core that `code` names and its field, else nil.
    static func fieldError(code: String) -> (field: PackField, text: String)? {
        switch code {
        case "pack_name_empty": (.name, "Bitte einen Namen eingeben.")
        case "pack_name_long": (.name, "Der Name ist zu lang (höchstens 80 Zeichen).")
        case "pack_weight": (.weight, "Das Gewicht muss zwischen 1 g und 100 kg liegen.")
        case "pack_count": (.count, "Die Anzahl muss zwischen 1 und 99 liegen.")
        case "pack_elevation": (.elevation, "Die Höhe muss zwischen 1 m und 9000 m liegen.")
        case "pack_too_many": (.items, "Ein Modul fasst höchstens 1000 Gegenstände.")
        default: nil
        }
    }

    /// An input error of the core (`pack_*`) that a form shows at its field;
    /// nil for any other error, which goes to the message line.
    static func fieldError(_ error: Error) -> (field: PackField, text: String)? {
        guard case CoreError.Failed(let code, _) = error else { return nil }
        return fieldError(code: code)
    }

    /// The text of any error of the packing pages; for a code without a German
    /// text the core's own message.
    static func error(_ error: Error) -> String {
        guard case CoreError.Failed(let code, let message) = error else { return error.localizedDescription }
        if let field = fieldError(code: code) { return field.text }
        switch code {
        case "pack_list_unreadable": return unreadable
        case "not_found": return "Den Eintrag gibt es nicht mehr"
        case "storage": return "Datenbankfehler"
        default: return message
        }
    }
}
