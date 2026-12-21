import XCTest
@testable import ZeroGridTrail

/// The bounds of `apps/base/ui/tests/stats-periods.test.mjs`, in the calendar of Berlin.
final class StatsPeriodsTests: XCTestCase {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }()

    private func date(_ year: Int, _ month: Int, _ day: Int, _ hour: Int = 0) -> Date {
        calendar.date(from: DateComponents(year: year, month: month, day: day, hour: hour))!
    }

    private func ms(_ year: Int, _ month: Int, _ day: Int) -> Int64 {
        Int64((date(year, month, day).timeIntervalSince1970 * 1000).rounded())
    }

    func testWeeksCoverTodayAndTwentyEightDays() {
        let query = StatsPeriods.query(
            .weeks, metric: .time, now: date(2026, 12, 10, 15), firstYear: 2024, calendar: calendar)
        XCTAssertEqual(query.period?.fromDay, "2026-11-13")
        XCTAssertEqual(query.period?.toDay, "2026-12-11")
        XCTAssertEqual(query.period?.fromMs, ms(2026, 11, 13))
        XCTAssertEqual(query.period?.toMs, ms(2026, 12, 11))
        XCTAssertEqual(query.bars.count, 28)
        XCTAssertEqual(query.bars.first?.fromDay, "2026-11-13")
        XCTAssertEqual(query.bars.last?.fromDay, "2026-12-10")
        XCTAssertEqual(query.bars.last?.toDay, "2026-12-11")
        XCTAssertEqual(query.previous?.fromDay, "2026-10-16")
        XCTAssertEqual(query.previous?.toDay, "2026-11-13")
        XCTAssertEqual(query.metric, "time")
    }

    func testWeeksAcrossTheClockChange() {
        let query = StatsPeriods.query(
            .weeks, metric: .distance, now: date(2026, 11, 5, 12), firstYear: nil, calendar: calendar)
        XCTAssertEqual(query.bars.count, 28)
        for (bar, next) in zip(query.bars, query.bars.dropFirst()) {
            XCTAssertEqual(bar.toMs, next.fromMs)
            XCTAssertEqual(bar.toDay, next.fromDay)
        }
        let change = query.bars.first { $0.fromDay == "2026-10-25" }
        XCTAssertEqual(change.map { $0.toMs - $0.fromMs }, 25 * 3600 * 1000)
        XCTAssertEqual(query.metric, "distance")
    }

    func testCurrentYearEndsTomorrow() {
        let december = StatsPeriods.query(
            .year(2026), metric: .ascent, now: date(2026, 12, 10, 15), firstYear: 2024, calendar: calendar)
        XCTAssertEqual(december.period?.fromDay, "2026-01-01")
        XCTAssertEqual(december.period?.toDay, "2026-12-11")
        XCTAssertEqual(december.bars.count, 12)
        XCTAssertEqual(december.bars[0].fromDay, "2026-01-01")
        XCTAssertEqual(december.bars[0].toDay, "2026-02-01")
        XCTAssertEqual(december.bars[11].fromDay, "2026-12-01")
        XCTAssertEqual(december.bars[11].toDay, "2026-12-11")
        XCTAssertEqual(december.previous?.fromDay, "2025-01-01")
        XCTAssertEqual(december.previous?.toDay, "2026-01-01")
        XCTAssertEqual(december.metric, "ascent")

        let march = StatsPeriods.query(
            .year(2026), metric: .time, now: date(2026, 3, 10, 9), firstYear: 2024, calendar: calendar)
        XCTAssertEqual(march.period?.toDay, "2026-03-11")
        XCTAssertEqual(march.bars.count, 12)
        XCTAssertEqual(march.bars[2].fromDay, "2026-03-01")
        XCTAssertEqual(march.bars[2].toDay, "2026-03-11")
        XCTAssertEqual(march.bars[3].fromMs, march.bars[3].toMs)
        XCTAssertEqual(march.bars[3].fromDay, "2026-03-11")
        XCTAssertEqual(march.bars[11].toMs, ms(2026, 3, 11))
        XCTAssertEqual(march.previous?.fromMs, ms(2025, 1, 1))
        XCTAssertEqual(march.previous?.toMs, ms(2026, 1, 1))
    }

    func testPastYearIsWhole() {
        let query = StatsPeriods.query(
            .year(2024), metric: .time, now: date(2026, 12, 10, 15), firstYear: 2024, calendar: calendar)
        XCTAssertEqual(query.period?.fromDay, "2024-01-01")
        XCTAssertEqual(query.period?.toDay, "2025-01-01")
        XCTAssertEqual(query.period?.fromMs, ms(2024, 1, 1))
        XCTAssertEqual(query.period?.toMs, ms(2025, 1, 1))
        XCTAssertEqual(query.bars.count, 12)
        XCTAssertEqual(query.bars[1].fromDay, "2024-02-01")
        XCTAssertEqual(query.bars[1].toDay, "2024-03-01")
        XCTAssertEqual(query.bars[11].toDay, "2025-01-01")
        XCTAssertEqual(query.previous?.fromDay, "2023-01-01")
        XCTAssertEqual(query.previous?.toDay, "2024-01-01")
    }

    func testAllHasOneBarPerYear() {
        let now = date(2026, 12, 10, 15)
        let query = StatsPeriods.query(.all, metric: .time, now: now, firstYear: 2024, calendar: calendar)
        XCTAssertNil(query.period)
        XCTAssertNil(query.previous)
        XCTAssertEqual(query.bars.count, 3)
        XCTAssertEqual(query.bars[0].fromDay, "2024-01-01")
        XCTAssertEqual(query.bars[0].toDay, "2025-01-01")
        XCTAssertEqual(query.bars[2].fromDay, "2026-01-01")
        XCTAssertEqual(query.bars[2].toDay, "2026-12-11")
        for firstYear in [nil, 2030] as [Int?] {
            let only = StatsPeriods.query(.all, metric: .time, now: now, firstYear: firstYear, calendar: calendar)
            XCTAssertEqual(only.bars.count, 1)
            XCTAssertEqual(only.bars[0].fromDay, "2026-01-01")
            XCTAssertEqual(only.bars[0].toDay, "2026-12-11")
        }
    }

    func testLabels() {
        let now = date(2026, 12, 10, 15)
        let weeks = StatsPeriods.barLabels(.weeks, now: now, firstYear: 2024, calendar: calendar)
        XCTAssertEqual(weeks.count, 28)
        XCTAssertEqual(weeks.first, "13")
        XCTAssertEqual(weeks.last, "10")
        XCTAssertEqual(weeks[18], "1")
        XCTAssertEqual(
            StatsPeriods.barLabels(.year(2025), now: now, firstYear: 2024, calendar: calendar), StatsTexts.months)
        XCTAssertEqual(
            StatsPeriods.barLabels(.all, now: now, firstYear: 2024, calendar: calendar), ["2024", "2025", "2026"])
        XCTAssertEqual(StatsPeriods.barLabels(.all, now: now, firstYear: nil, calendar: calendar), ["2026"])
    }

    func testStepping() {
        let now = date(2026, 12, 10, 15)
        XCTAssertTrue(StatsPeriods.canStep(.year(2026), by: -1, now: now, firstYear: 2024, calendar: calendar))
        XCTAssertFalse(StatsPeriods.canStep(.year(2026), by: 1, now: now, firstYear: 2024, calendar: calendar))
        XCTAssertFalse(StatsPeriods.canStep(.year(2024), by: -1, now: now, firstYear: 2024, calendar: calendar))
        XCTAssertTrue(StatsPeriods.canStep(.year(2024), by: 1, now: now, firstYear: 2024, calendar: calendar))
        XCTAssertFalse(StatsPeriods.canStep(.year(2026), by: -1, now: now, firstYear: nil, calendar: calendar))
        for period in [StatsPeriod.weeks, .all] {
            XCTAssertFalse(StatsPeriods.canStep(period, by: -1, now: now, firstYear: 2024, calendar: calendar))
            XCTAssertFalse(StatsPeriods.canStep(period, by: 1, now: now, firstYear: 2024, calendar: calendar))
        }
    }

    func testYearOfATime() {
        XCTAssertEqual(StatsPeriods.year(of: ms(2025, 1, 1), calendar: calendar), 2025)
        XCTAssertEqual(StatsPeriods.year(of: ms(2025, 1, 1) - 1, calendar: calendar), 2024)
        // 00:30 on New Year's Day in Berlin is still the old year in UTC.
        let newYear = ms(2026, 1, 1) + 30 * 60 * 1000
        XCTAssertEqual(StatsPeriods.year(of: newYear, calendar: calendar), 2026)
    }

    func testMetricNamesAreTheCoresNames() {
        XCTAssertEqual(StatsMetric.allCases.map(\.rawValue), ["time", "distance", "ascent", "energy"])
        XCTAssertEqual(StatsMetric.allCases.map(\.title), ["Zeit", "Distanz", "Aufstieg", "Energie"])
        XCTAssertEqual(StatsPeriods.weeksDays, 28)
    }
}
