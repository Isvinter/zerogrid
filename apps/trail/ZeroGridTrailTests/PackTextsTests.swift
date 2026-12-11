import XCTest
@testable import ZeroGridTrail

/// The texts of the packing pages as Base writes them (`gear.*`, `pack.*`,
/// `error.pack_*` in `apps/base/ui/src/i18n/de.ts`, composed as
/// `apps/base/ui/src/pack-list.ts` and `gear-modules.ts` do).
final class PackTextsTests: XCTestCase {
    private struct Other: Error {}

    private func item(_ name: String = "Schlauch", weightG: UInt32? = nil, count: UInt32 = 1,
                      sources: [String] = [], byHand: Bool = false) -> PackItem {
        PackItem(id: "g", name: name, weightG: weightG, worn: false, count: count, checked: false,
                 sources: sources, byHand: byHand)
    }

    private func weight(total: UInt64 = 0, pack: UInt64 = 0, missing: [String] = []) -> PackWeight {
        PackWeight(totalG: total, packG: pack, missing: missing, gearCount: 0)
    }

    private func module(sports: [String] = [], duration: String = "any", minEleM: UInt32? = nil,
                        manualOnly: Bool = false) -> PackModule {
        PackModule(id: "m", name: "MTB", sports: sports, duration: duration, minEleM: minEleM,
                   manualOnly: manualOnly, items: [], weight: weight())
    }

    private func gear(modules: UInt32) -> PackGear {
        PackGear(id: "g", name: "Schlauch", category: "tools", weightG: 120, worn: false, modules: modules)
    }

    func testCategoriesInTheOrderOfBase() {
        XCTAssertEqual(PackTexts.categories.map(\.id),
                       ["clothing", "shoes", "safety", "sport_gear", "tools", "tech", "overnight", "food", "other"])
        XCTAssertEqual(PackTexts.categories.map(\.name),
                       ["Bekleidung", "Schuhe", "Schutz & Sicherheit", "Sportgerät", "Werkzeug & Ersatzteile",
                        "Technik", "Übernachtung", "Verpflegung", "Sonstiges"])
        XCTAssertEqual(PackTexts.category("tech"), "Technik")
        XCTAssertEqual(PackTexts.category("newer_one"), "newer_one")
    }

    func testSportsDurationsAndLengths() {
        XCTAssertEqual(PackTexts.sports.map(\.id), ["road_bike", "trekking", "mtb", "longboard", "hike", "ski_tour"])
        XCTAssertEqual(PackTexts.sports.map(\.name), ["Rennrad", "Trekkingrad", "MTB", "Longboard", "Wandern", "Skitour"])
        XCTAssertEqual(PackTexts.sport("hike"), "Wandern")
        XCTAssertEqual(PackTexts.sport("kite"), "kite")
        XCTAssertEqual(PackTexts.durations.map(\.id), ["any", "multi_day", "tent"])
        XCTAssertEqual(PackTexts.durations.map(\.name), ["egal", "Mehrtagestour", "Mehrtagestour mit Zelt"])
        XCTAssertEqual(PackTexts.lengths.map(\.id), ["day", "multi_day", "multi_day_tent"])
        XCTAssertEqual(PackTexts.lengths.map(\.name), ["Tagestour", "Mehrtagestour", "Mehrtagestour mit Zelt"])
    }

    func testWeight() {
        XCTAssertEqual(PackTexts.weight(0), "0 g")
        XCTAssertEqual(PackTexts.weight(310), "310 g")
        XCTAssertEqual(PackTexts.weight(999), "999 g")
        XCTAssertEqual(PackTexts.weight(1000), "1,0 kg")
        XCTAssertEqual(PackTexts.weight(1200), "1,2 kg")
        XCTAssertEqual(PackTexts.weight(7449), "7,4 kg")
        XCTAssertEqual(PackTexts.weight(7450), "7,5 kg")
        // Base writes no thousands dot.
        XCTAssertEqual(PackTexts.weight(1_234_567), "1234,6 kg")
        // The largest sum still rounds without overflowing.
        XCTAssertEqual(PackTexts.weight(UInt64.max), "18446744073709551,6 kg")
    }

    func testItemWeightIsWeightTimesCount() {
        XCTAssertEqual(PackTexts.itemWeight(item(weightG: nil, count: 3)), "–")
        XCTAssertEqual(PackTexts.itemWeight(item(weightG: 155, count: 2)), "310 g")
        XCTAssertEqual(PackTexts.itemWeight(item(weightG: 600, count: 2)), "1,2 kg")
        XCTAssertEqual(PackTexts.itemWeight(item(weightG: 100_000, count: 99)), "9900,0 kg")
    }

    func testTitleShowsTheCountAboveOne() {
        XCTAssertEqual(PackTexts.title(item(count: 1)), "Schlauch")
        XCTAssertEqual(PackTexts.title(item(count: 2)), "2 × Schlauch")
    }

    func testSourcesWithByHand() {
        XCTAssertEqual(PackTexts.sources(item()), "")
        XCTAssertEqual(PackTexts.sources(item(sources: ["MTB", "Zelt"])), "MTB, Zelt")
        XCTAssertEqual(PackTexts.sources(item(sources: ["MTB"], byHand: true)), "MTB, von Hand")
        XCTAssertEqual(PackTexts.sources(item(byHand: true)), "von Hand")
    }

    func testSummaryShowsOneValueIfBothAreTheSame() {
        XCTAssertEqual(PackTexts.summary(weight(total: 9100, pack: 7400)), "Rucksack 7,4 kg · gesamt 9,1 kg")
        XCTAssertEqual(PackTexts.summary(weight(total: 9100, pack: 9100)), "9,1 kg")
        XCTAssertEqual(PackTexts.summary(weight(total: 0, pack: 0)), "0 g")
    }

    func testMissingNamesAtMostThree() {
        XCTAssertNil(PackTexts.missing(weight(missing: [])))
        XCTAssertEqual(PackTexts.missing(weight(missing: ["a"])), "ohne: a")
        XCTAssertEqual(PackTexts.missing(weight(missing: ["a", "b", "c"])), "ohne: a, b, c")
        XCTAssertEqual(PackTexts.missing(weight(missing: ["a", "b", "c", "d"])), "ohne: a, b, c und 1 weitere")
        XCTAssertEqual(PackTexts.missing(weight(missing: ["a", "b", "c", "d", "e", "f", "g", "h"])),
                       "ohne: a, b, c und 5 weitere")
    }

    func testProgress() {
        XCTAssertEqual(PackTexts.progress(packed: 3, total: 28), "3 von 28 gepackt")
        XCTAssertEqual(PackTexts.progress(packed: 0, total: 0), "0 von 0 gepackt")
    }

    func testPieces() {
        XCTAssertEqual(PackTexts.pieces(0), "0 Gegenstände")
        XCTAssertEqual(PackTexts.pieces(1), "1 Gegenstand")
        XCTAssertEqual(PackTexts.pieces(3), "3 Gegenstände")
    }

    func testConditionsInFixedOrder() {
        XCTAssertEqual(PackTexts.conditions(module()), "immer")
        XCTAssertEqual(PackTexts.conditions(module(sports: ["mtb"], minEleM: 2000, manualOnly: true)), "nur von Hand")
        XCTAssertEqual(PackTexts.conditions(module(sports: ["mtb"], duration: "tent", minEleM: 2000)),
                       "MTB · mit Zelt · ab 2000 m")
        XCTAssertEqual(PackTexts.conditions(module(sports: ["hike", "road_bike"], duration: "multi_day")),
                       "Rennrad · Wandern · Mehrtagestour")
        // A sport this app does not know is left out, as Base does.
        XCTAssertEqual(PackTexts.conditions(module(sports: ["kite"])), "immer")
    }

    func testFieldErrorsWithTheTextsOfBase() {
        let cases: [(String, PackField, String)] = [
            ("pack_name_empty", .name, "Bitte einen Namen eingeben."),
            ("pack_name_long", .name, "Der Name ist zu lang (höchstens 80 Zeichen)."),
            ("pack_weight", .weight, "Das Gewicht muss zwischen 1 g und 100 kg liegen."),
            ("pack_count", .count, "Die Anzahl muss zwischen 1 und 99 liegen."),
            ("pack_elevation", .elevation, "Die Höhe muss zwischen 1 m und 9000 m liegen."),
            ("pack_too_many", .items, "Ein Modul fasst höchstens 1000 Gegenstände."),
        ]
        for (code, field, text) in cases {
            let found = PackTexts.fieldError(CoreError.Failed(code: code, message: "english"))
            XCTAssertEqual(found?.field, field, code)
            XCTAssertEqual(found?.text, text, code)
            XCTAssertEqual(PackTexts.fieldError(code: code)?.field, field, code)
            // Shown in the message line, the same words.
            XCTAssertEqual(PackTexts.error(CoreError.Failed(code: code, message: "english")), text, code)
        }
        XCTAssertNil(PackTexts.fieldError(CoreError.Failed(code: "storage", message: "x")))
        XCTAssertNil(PackTexts.fieldError(CoreError.Failed(code: "pack_other", message: "x")))
        XCTAssertNil(PackTexts.fieldError(CoreError.PlanNotShown(message: "pack_weight")))
        XCTAssertNil(PackTexts.fieldError(Other()))
    }

    func testErrorTexts() {
        XCTAssertEqual(PackTexts.error(CoreError.Failed(code: "pack_list_unreadable", message: "x")),
                       "Diese Packliste wurde mit einer neueren Version angelegt oder ist beschädigt."
                           + " Sie lässt sich hier nur entfernen.")
        XCTAssertEqual(PackTexts.error(CoreError.Failed(code: "pack_list_unreadable", message: "x")),
                       PackTexts.unreadable)
        XCTAssertEqual(PackTexts.error(CoreError.Failed(code: "not_found", message: "x")),
                       "Den Eintrag gibt es nicht mehr")
        XCTAssertEqual(PackTexts.error(CoreError.Failed(code: "storage", message: "x")), "Datenbankfehler")
        // A code without a German text keeps the core's own message.
        XCTAssertEqual(PackTexts.error(CoreError.Failed(code: "something_new", message: "Core says so")),
                       "Core says so")
    }

    func testQuestions() {
        XCTAssertEqual(PackTexts.resetQuestion(5), "Alle 5 Haken entfernen?")
        XCTAssertEqual(PackTexts.deleteListQuestion(route: "Brocken"),
                       "Die Packliste von ‚Brocken‘ entfernen? Deine Angaben und Haken gehen verloren, die Route bleibt.")
        XCTAssertEqual(PackTexts.deleteGearQuestion(gear(modules: 0)), "‚Schlauch‘ löschen?")
        XCTAssertEqual(PackTexts.deleteGearQuestion(gear(modules: 1)),
                       "‚Schlauch‘ löschen? Er steht in 1 Modul und verschwindet dort.")
        XCTAssertEqual(PackTexts.deleteGearQuestion(gear(modules: 3)),
                       "‚Schlauch‘ löschen? Er steht in 3 Modulen und verschwindet dort.")
        XCTAssertEqual(PackTexts.deleteModuleQuestion("MTB"),
                       "Modul ‚MTB‘ löschen? Die Gegenstände bleiben in der Ausrüstung.")
    }

    func testRowsOfTheTabAndThePages() {
        XCTAssertEqual(PackTexts.shortProgress(packed: 3, total: 28), "3 von 28")
        XCTAssertEqual(PackTexts.showRemoved(2), "Gestrichene zeigen (2)")
        XCTAssertEqual(PackTexts.moduleCount("Schlauch"), "Anzahl von Schlauch")
        XCTAssertEqual(PackTexts.gearFacts(gear(modules: 0)), "")
        XCTAssertEqual(PackTexts.gearFacts(gear(modules: 1)), "in 1 Modul")
        var worn = gear(modules: 2)
        worn.worn = true
        XCTAssertEqual(PackTexts.gearFacts(worn), "am Körper · in 2 Modulen")
        XCTAssertEqual(PackTexts.gearWeight(gear(modules: 0)), "120 g")
        var light = gear(modules: 0)
        light.weightG = nil
        XCTAssertEqual(PackTexts.gearWeight(light), "–")
        var mtb = module(sports: ["mtb"])
        mtb.weight = PackWeight(totalG: 2400, packG: 2400, missing: [], gearCount: 3)
        XCTAssertEqual(PackTexts.moduleFacts(mtb), "MTB · 3 Gegenstände · 2,4 kg")
    }

    func testFixedTexts() {
        XCTAssertEqual(PackTexts.gearDeletedElsewhere, "Dieser Gegenstand wurde auf einem anderen Gerät gelöscht.")
        XCTAssertEqual(PackTexts.moduleDeletedElsewhere, "Dieses Modul wurde auf einem anderen Gerät gelöscht.")
        XCTAssertEqual(PackTexts.alwaysHint, "Ohne Bedingung ist das Modul in jeder Packliste dabei.")
        XCTAssertEqual(PackTexts.reset, "Haken zurücksetzen")
        XCTAssertEqual(PackTexts.deleteList, "Packliste entfernen")
        XCTAssertEqual(PackTexts.byHand, "von Hand")
    }
}
