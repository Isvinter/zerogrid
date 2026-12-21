import XCTest
@testable import ZeroGridTrail

final class TourFactsTests: XCTestCase {
    private func view(
        ascent: Double? = nil, descent: Double? = nil, top: Double? = nil, average: Double? = nil,
        fastest: Double? = nil, energy: TourEnergyInfo = .fixture()
    ) -> TrackView {
        let summary = TrackSummary(
            id: "t1", name: nil, activity: "hike", startedMs: 0, distanceM: 12_400, movingS: 7_200, ascentM: ascent,
            sync: "", takenFrom: nil, counts: true)
        return TrackView(
            summary: summary, segments: [], descentM: descent, maxEleM: top, avgMovingSpeedMps: average,
            maxSpeedMps: fastest, elapsedS: 9_000, sections: [], media: [], pointsHere: true,
            energy: energy)
    }

    private func table(_ track: TrackView) -> [String: String] {
        Dictionary(uniqueKeysWithValues: TourFacts.rows(track).map { ($0.0, $0.1) })
    }

    func testAFullTourInSevenRows() {
        let rows = TourFacts.rows(view(ascent: 812, descent: 790, top: 1_650, average: 1.5, fastest: 2.5))
        XCTAssertEqual(
            rows.map(\.0),
            ["Aktivität", "Start", "Distanz", "Gesamt / in Bewegung", "Aufstieg / Abstieg", "Ø / Höchsttempo",
             "Höchster Punkt"])
        let facts = Dictionary(uniqueKeysWithValues: rows.map { ($0.0, $0.1) })
        XCTAssertEqual(facts["Gesamt / in Bewegung"], "2:30 h / 2:00 h")
        XCTAssertEqual(facts["Aufstieg / Abstieg"], "812 m / 790 m")
        XCTAssertEqual(facts["Ø / Höchsttempo"], "\(Format.kmhNumber(1.5)) km/h / \(Format.kmhNumber(2.5)) km/h")
        XCTAssertEqual(facts["Höchster Punkt"], Format.elevation(1_650))
    }

    func testWithoutElevationsTheRowsAreLeftOut() {
        let facts = table(view(average: 1.5, fastest: 2.5))
        XCTAssertNil(facts["Aufstieg / Abstieg"])
        XCTAssertNil(facts["Höchster Punkt"])
        XCTAssertNotNil(facts["Ø / Höchsttempo"])
    }

    func testWithoutSpeedsTheRowIsLeftOut() {
        let facts = table(view(ascent: 812, descent: 790, top: 1_650))
        XCTAssertNil(facts["Ø / Höchsttempo"])
        XCTAssertNotNil(facts["Aufstieg / Abstieg"])
    }

    func testOnlyTheAscentLeavesADash() {
        let facts = table(view(ascent: 812, average: 1.5))
        XCTAssertEqual(facts["Aufstieg / Abstieg"], "812 m / –")
        XCTAssertEqual(facts["Ø / Höchsttempo"], "\(Format.kmhNumber(1.5)) km/h / –")
    }

    func testWithoutAModelThereIsNoEnergyRow() {
        XCTAssertNil(table(view(top: 1_650))["Energie"])
        XCTAssertNil(table(view(energy: .fixture(status: "not_counted")))["Energie"])
    }

    func testEnergyComesAfterTheHighestPointWithItsMeaningInTheNextRow() {
        let energy = TourEnergyInfo.fixture(status: "value", netKcal: 410, netKj: 1_720, grossKcal: 540, sections: [410])
        let rows = TourFacts.rows(view(top: 1_650, energy: energy))
        XCTAssertEqual(rows.suffix(3).map(\.0), ["Höchster Punkt", "Energie", ""])
        XCTAssertEqual(rows.last?.1, "zusätzlich zum Grundumsatz · gesamt ca. 540 kcal")
        XCTAssertEqual(table(view(energy: energy))["Energie"], "ca. 410 kcal · 1.720 kJ")
    }

    func testAStateWithoutNumberIsOneRow() {
        let rows = TourFacts.rows(view(energy: .fixture(status: "no_body")))
        XCTAssertEqual(rows.last?.0, "Energie")
        XCTAssertEqual(rows.last?.1, "Körperdaten fehlen")
    }
}
