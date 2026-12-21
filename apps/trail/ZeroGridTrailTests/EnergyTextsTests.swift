import XCTest
@testable import ZeroGridTrail

/// The cases of `apps/base/ui/tests/body-logic.test.mjs` for the energy lines.
final class EnergyTextsTests: XCTestCase {
    private func value(
        status: String = "value", net: Double? = 410, kj: Double? = 1_720, gross: Double? = 540,
        partial: Bool = false
    ) -> TourEnergyInfo {
        .fixture(status: status, netKcal: net, netKj: kj, grossKcal: gross, sections: [net], partial: partial)
    }

    private func assertLine(_ energy: TourEnergyInfo, _ main: String, _ sub: String?, line: UInt = #line) {
        guard let text = EnergyTexts.line(energy) else { return XCTFail("no line", line: line) }
        XCTAssertEqual(text.main, main, line: line)
        XCTAssertEqual(text.sub, sub, line: line)
    }

    func testAValueShowsKcalAndKjAndTheGrossTotalBelow() {
        assertLine(value(), "ca. 410 kcal · 1.720 kJ", "zusätzlich zum Grundumsatz · gesamt ca. 540 kcal")
    }

    func testPartialSaysSectionsHaveNoValue() {
        assertLine(
            value(net: 1_050, kj: 4_400, gross: 1_300, partial: true), "ca. 1.050 kcal · 4.400 kJ",
            "zusätzlich zum Grundumsatz · gesamt ca. 1.300 kcal · ohne Abschnitte ohne Angabe")
    }

    func testStatesWithoutANumber() {
        assertLine(value(status: "no_body", net: nil, kj: nil, gross: nil), "Körperdaten fehlen", nil)
        assertLine(value(status: "waiting", net: nil, kj: nil, gross: nil), "wird berechnet", nil)
        assertLine(value(status: "unavailable", net: nil, kj: nil, gross: nil), "nicht berechenbar", nil)
    }

    func testNoModelNotCountedAndUnknownStatusHaveNoLine() {
        for status in ["no_model", "not_counted", "something_new", ""] {
            XCTAssertNil(EnergyTexts.line(.fixture(status: status)), status)
        }
    }

    func testAMissingNumberNeverShowsAsZero() {
        assertLine(value(net: nil), "wird berechnet", nil)
        assertLine(value(kj: nil), "wird berechnet", nil)
    }

    func testATinyTourNeverShowsCaZero() throws {
        let tiny = EnergyTexts.line(value(net: 0, kj: 10, gross: 0))
        XCTAssertEqual(tiny?.main, "unter 10 kcal")
        XCTAssertEqual(tiny?.sub, "zusätzlich zum Grundumsatz · gesamt unter 10 kcal")
        let texts = [try XCTUnwrap(tiny?.main), try XCTUnwrap(tiny?.sub), try XCTUnwrap(EnergyTexts.section(0))]
        for text in texts {
            XCTAssertFalse(text.contains("ca. 0"))
        }
        assertLine(value(net: 10, kj: 40, gross: 30), "ca. 10 kcal · 40 kJ", "zusätzlich zum Grundumsatz · gesamt ca. 30 kcal")
        XCTAssertEqual(EnergyTexts.section(10), "ca. 10 kcal")
    }

    /// A number that is no number (NaN, infinite) counts as missing: never "ca. 0 kcal".
    func testANonFiniteNumberCountsAsMissing() {
        for odd in [Double.nan, .infinity, -.infinity] {
            assertLine(value(net: odd), "wird berechnet", nil)
            assertLine(value(kj: odd), "wird berechnet", nil)
            assertLine(value(gross: odd), "ca. 410 kcal · 1.720 kJ", "zusätzlich zum Grundumsatz")
            XCTAssertNil(EnergyTexts.section(odd), "\(odd)")
        }
    }

    func testWithoutAGrossTotalTheSubLineHasNoTotal() {
        assertLine(value(gross: nil), "ca. 410 kcal · 1.720 kJ", "zusätzlich zum Grundumsatz")
    }

    func testSectionShowsAValueAndNothingForARest() {
        XCTAssertEqual(EnergyTexts.section(120), "ca. 120 kcal")
        XCTAssertEqual(EnergyTexts.section(1_050), "ca. 1.050 kcal")
        XCTAssertNil(EnergyTexts.section(nil))
    }

    func testNumberGroupsThousandsWithAPoint() {
        XCTAssertEqual(EnergyTexts.number(0), "0")
        XCTAssertEqual(EnergyTexts.number(999), "999")
        XCTAssertEqual(EnergyTexts.number(1_000), "1.000")
        XCTAssertEqual(EnergyTexts.number(1_720), "1.720")
        XCTAssertEqual(EnergyTexts.number(12_500), "12.500")
        XCTAssertEqual(EnergyTexts.number(1_234_567), "1.234.567")
        XCTAssertEqual(EnergyTexts.number(1e300), "1.000.000.000.000.000")
        XCTAssertEqual(EnergyTexts.number(-1_720), "-1.720")
    }

    func testSyncNamesEachStateAndOnlyPasswordStatesAskForIt() {
        XCTAssertEqual(EnergyTexts.sync("ready").text, "Verschlüsselt auf dem Server · auf diesem Gerät lesbar")
        XCTAssertFalse(EnergyTexts.sync("ready").asksPassword)
        XCTAssertEqual(EnergyTexts.sync("device_only").text, "Nur auf diesem Gerät")
        XCTAssertFalse(EnergyTexts.sync("device_only").asksPassword)
        XCTAssertEqual(EnergyTexts.sync("needs_password").text, "Passwort nötig, um mit dem Server abzugleichen")
        XCTAssertTrue(EnergyTexts.sync("needs_password").asksPassword)
        XCTAssertEqual(
            EnergyTexts.sync("unreadable").text,
            "Die Körperdaten auf dem Server sind mit einem früheren Passwort verschlüsselt. "
                + "Öffne ein Gerät, das sie noch hat, oder trage sie hier neu ein.")
        // Sealed with a former password: the current one cannot open it, so no prompt.
        XCTAssertFalse(EnergyTexts.sync("unreadable").asksPassword)
    }

    func testBodyErrorsNameTheRangeAndOthersGoToTheAccountTexts() {
        func failed(_ code: String) -> Error { CoreError.Failed(code: code, message: "x") }
        XCTAssertEqual(EnergyTexts.error(failed("body_height")), "Die Größe muss zwischen 80 und 250 cm liegen.")
        XCTAssertEqual(EnergyTexts.error(failed("body_birth_year")), "Das Geburtsjahr muss zwischen 1900 und diesem Jahr liegen.")
        XCTAssertEqual(EnergyTexts.error(failed("body_weight")), "Das Gewicht muss zwischen 20 und 300 kg liegen.")
        XCTAssertEqual(EnergyTexts.error(failed("body_bike")), "Das Radgewicht muss zwischen 0 und 50 kg liegen.")
        XCTAssertEqual(EnergyTexts.error(failed("body_extra_load")), "Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.")
        XCTAssertEqual(
            EnergyTexts.error(failed("body_damaged")),
            "Die Körperdaten auf diesem iPhone lassen sich nicht lesen. Sie bleiben, wie sie sind.")
        XCTAssertEqual(EnergyTexts.error(failed("wrong_password")), "Passwort falsch")
        XCTAssertEqual(
            EnergyTexts.error(CoreError.TooManyAttempts(retryAfterS: 30, message: "x")),
            "Zu viele Versuche. Bitte in 30 Sekunden noch einmal.")
    }
}
