import XCTest
@testable import ZeroGridTrail

/// The texts of the statistics as Base writes them (`statistics.*` in `apps/base/ui/src/i18n/de.ts`).
final class StatsTextsTests: XCTestCase {
    private func record(_ kind: String, activity: String? = nil, value: Double = 0,
                        name: String? = nil, startedMs: Int64? = nil) -> StatsRecord {
        StatsRecord(kind: kind, activity: activity, value: value, tour: "t", name: name, startedMs: startedMs)
    }

    private func milestone(_ ladder: String, activity: String? = nil, reached: Double? = nil,
                           reachedAtMs: Int64? = nil, next: Double? = nil, remaining: Double? = nil) -> StatsMilestone {
        StatsMilestone(ladder: ladder, activity: activity, current: 0, reached: reached,
                       reachedAtMs: reachedAtMs, next: next, remaining: remaining)
    }

    private func sport(_ activity: String, moving: Double, distance: Double) -> StatsSport {
        StatsSport(activity: activity, distanceM: distance, ascentM: 0, descentM: 0, movingS: moving)
    }

    func testPreviousNote() {
        XCTAssertEqual(StatsTexts.previousNote(.weeks, value: "12,5 km"), "davor: 12,5 km")
        XCTAssertEqual(StatsTexts.previousNote(.year(2026), value: "1.210 m"), "2025: 1.210 m")
        XCTAssertNil(StatsTexts.previousNote(.all, value: "1:00 h"))
    }

    func testBarValueAndText() {
        let bar = StatsBar(movingS: 3600, distanceM: 12000, ascentM: 800)
        XCTAssertEqual(StatsTexts.barValue(bar, metric: .time), 3600)
        XCTAssertEqual(StatsTexts.barValue(bar, metric: .distance), 12000)
        XCTAssertEqual(StatsTexts.barValue(bar, metric: .ascent), 800)
        XCTAssertEqual(StatsTexts.barText(bar, metric: .time), "1:00 h")
        XCTAssertEqual(StatsTexts.barText(bar, metric: .distance), "12,0 km")
        XCTAssertEqual(StatsTexts.barText(bar, metric: .ascent), "800 m")
    }

    func testChartValueIsInTheUnitShown() {
        let bar = StatsBar(movingS: 5400, distanceM: 12500, ascentM: 800)
        XCTAssertEqual(StatsTexts.chartValue(bar, metric: .time), 1.5)
        XCTAssertEqual(StatsTexts.chartValue(bar, metric: .distance), 12.5)
        XCTAssertEqual(StatsTexts.chartValue(bar, metric: .ascent), 800)
        // A step of the value axis, in the same unit.
        XCTAssertEqual(StatsTexts.axisText(1.5, metric: .time), "1:30 h")
        XCTAssertEqual(StatsTexts.axisText(2, metric: .time), "2:00 h")
        XCTAssertEqual(StatsTexts.axisText(12.5, metric: .distance), "12,5 km")
        XCTAssertEqual(StatsTexts.axisText(400, metric: .ascent), "400 m")
    }

    func testEmptyOnlyWithoutAnyTour() {
        let none = StatsSums(distanceM: 0, ascentM: 0, descentM: 0, movingS: 0, pauseS: 0, tours: 0)
        func stats(firstTourMs: Int64? = nil, records: [StatsRecord] = [], waiting: UInt32 = 0) -> TourStats {
            TourStats(
                sums: none, previous: nil, sports: [], bars: [], records: records, milestones: [], waiting: waiting,
                firstTourMs: firstTourMs)
        }
        XCTAssertTrue(StatsTexts.isEmpty(stats()))
        // A tour without any positive value still has a start: the page shows its periods.
        XCTAssertFalse(StatsTexts.isEmpty(stats(firstTourMs: 1_700_000_000_000)))
        XCTAssertFalse(StatsTexts.isEmpty(stats(records: [record("longest_tour", value: 12353)])))
        XCTAssertFalse(StatsTexts.isEmpty(stats(waiting: 2)))
    }

    func testSportFacts() {
        let row = StatsSport(activity: "bike", distanceM: 123_456, ascentM: 1210, descentM: 1180, movingS: 7500)
        XCTAssertEqual(StatsTexts.sportFacts(row), "2:05 h · 123 km · ↑ 1.210 m · ↓ 1.180 m")
    }

    func testSportShare() {
        let rows = [sport("hike", moving: 7200, distance: 0), sport("bike", moving: 1800, distance: 0)]
        XCTAssertEqual(StatsTexts.sportShare(rows[0], of: rows, metric: .time), 1.0)
        XCTAssertEqual(StatsTexts.sportShare(rows[1], of: rows, metric: .time), 0.25)
        XCTAssertEqual(StatsTexts.sportShare(rows[0], of: rows, metric: .distance), 0)
        XCTAssertEqual(StatsTexts.sportShare(rows[1], of: rows, metric: .distance), 0)
    }

    func testRecordTitle() {
        XCTAssertEqual(StatsTexts.recordTitle(record("longest_tour")), "Längste Tour")
        XCTAssertEqual(StatsTexts.recordTitle(record("most_ascent")), "Meiste Höhenmeter")
        XCTAssertEqual(StatsTexts.recordTitle(record("longest_moving")), "Längste Zeit in Bewegung")
        XCTAssertEqual(StatsTexts.recordTitle(record("highest_point")), "Höchster Punkt")
        XCTAssertEqual(StatsTexts.recordTitle(record("top_speed")), "Höchstgeschwindigkeit")
        XCTAssertEqual(StatsTexts.recordTitle(record("longest_tour", activity: "bike")), "Rad: längste Tour")
        XCTAssertEqual(StatsTexts.recordTitle(record("most_ascent", activity: "hike")), "Wandern: meiste Höhenmeter")
        XCTAssertEqual(
            StatsTexts.recordTitle(record("longest_moving", activity: "mtb")), "MTB: längste Zeit in Bewegung")
        XCTAssertEqual(StatsTexts.recordTitle(record("highest_point", activity: "ski_tour")), "Skitour: höchster Punkt")
        XCTAssertEqual(
            StatsTexts.recordTitle(record("top_speed", activity: "other")), "Keine Angabe: Höchstgeschwindigkeit")
    }

    func testRecordValue() {
        XCTAssertEqual(StatsTexts.recordValue(record("longest_tour", value: 12353)), "12,35 km")
        XCTAssertEqual(StatsTexts.recordValue(record("most_ascent", value: 1210)), "1.210 m")
        XCTAssertEqual(StatsTexts.recordValue(record("highest_point", value: 2962.4)), "2.962 m")
        XCTAssertEqual(StatsTexts.recordValue(record("longest_moving", value: 7500)), "2:05 h")
        XCTAssertEqual(StatsTexts.recordValue(record("top_speed", value: 12.5)), "45,0 km/h")
    }

    func testRecordName() {
        let date: (Int64) -> String = { $0 == 1_700_000_000_000 ? "14.11.2023" : "?" }
        XCTAssertEqual(
            StatsTexts.recordName(record("longest_tour", name: "Brocken", startedMs: 1_700_000_000_000), date: date),
            "Brocken")
        XCTAssertEqual(
            StatsTexts.recordName(record("longest_tour", startedMs: 1_700_000_000_000), date: date), "14.11.2023")
        XCTAssertEqual(StatsTexts.recordName(record("longest_tour"), date: date), "Tour")
    }

    func testLadderName() {
        XCTAssertEqual(StatsTexts.ladderName(milestone("ascent"), value: 10000), "10.000 Höhenmeter")
        XCTAssertEqual(StatsTexts.ladderName(milestone("distance"), value: 500_000), "500 km")
        XCTAssertEqual(StatsTexts.ladderName(milestone("distance_of", activity: "bike"), value: 100_000), "100 km Rad")
    }

    func testMilestoneReached() {
        let date: (Int64) -> String = { $0 == 1_773_273_600_000 ? "12.03.2026" : "?" }
        XCTAssertEqual(
            StatsTexts.milestoneReached(
                milestone("ascent", reached: 10000, reachedAtMs: 1_773_273_600_000), date: date),
            "✓ 10.000 Höhenmeter · 12.03.2026")
        XCTAssertEqual(
            StatsTexts.milestoneReached(milestone("distance", reached: 500_000), date: date), "✓ 500 km")
        XCTAssertNil(StatsTexts.milestoneReached(milestone("distance", next: 100_000, remaining: 5000), date: date))
    }

    func testMilestoneNext() {
        let distance = StatsTexts.milestoneNext(milestone("distance", next: 500_000, remaining: 1200))
        XCTAssertEqual(distance, "500 km – noch 1,2 km")
        XCTAssertTrue(distance?.contains("noch 1,2 km") ?? false)
        XCTAssertEqual(
            StatsTexts.milestoneNext(milestone("ascent", next: 25000, remaining: 850)),
            "25.000 Höhenmeter – noch 850 m")
        XCTAssertEqual(
            StatsTexts.milestoneNext(milestone("distance_of", activity: "mtb", next: 2_500_000, remaining: 150_000)),
            "2.500 km MTB – noch 150 km")
        XCTAssertNil(StatsTexts.milestoneNext(milestone("ascent", reached: 1_000_000)))
    }

    func testWaiting() {
        XCTAssertNil(StatsTexts.waiting(0))
        XCTAssertEqual(StatsTexts.waiting(1), "1 Tour wird noch berechnet")
        XCTAssertEqual(StatsTexts.waiting(3), "3 Touren werden noch berechnet")
    }

    func testMonths() {
        XCTAssertEqual(StatsTexts.months.count, 12)
        XCTAssertEqual(StatsTexts.months[2], "Mär")
        XCTAssertEqual(StatsTexts.months[11], "Dez")
    }
}
