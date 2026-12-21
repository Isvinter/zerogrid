import Foundation

/// The period the statistics page shows.
enum StatsPeriod: Equatable {
    /// The last four weeks, today included.
    case weeks
    case year(Int)
    /// Everything, one bar per year.
    case all
}

/// What the bars and the order of the sports are measured in.
enum StatsMetric: String, CaseIterable {
    // The raw value is the core's name of the measure.
    case time, distance, ascent, energy

    var title: String {
        switch self {
        case .time: "Zeit"
        case .distance: "Distanz"
        case .ascent: "Aufstieg"
        case .energy: "Energie"
        }
    }
}

/// The time bounds of the statistics: which period, which period before it
/// and which bars a choice of the page asks for. Follows
/// `apps/base/ui/src/stats-periods.ts` line by line.
///
/// Every bound is the start of a day of `calendar`, made with
/// `startOfDay` and `date(byAdding:)`, never by adding 86 400 s: a day with a
/// change of summer time has 23 or 25 hours.
enum StatsPeriods {
    /// Calendar days of "weeks", today included.
    static let weeksDays = 28

    /// Period, previous period and bars for a choice; `now` and `firstYear` come from outside.
    static func query(
        _ period: StatsPeriod, metric: StatsMetric, now: Date, firstYear: Int?, calendar: Calendar
    ) -> StatsQuery {
        switch period {
        case .weeks:
            let begin = dayStart(now, 1 - weeksDays, calendar)
            return StatsQuery(
                period: span(begin, dayStart(now, 1, calendar), calendar),
                previous: span(dayStart(now, 1 - 2 * weeksDays, calendar), begin, calendar),
                bars: weekDays(now, calendar).map { day in
                    span(day, dayStart(day, 1, calendar), calendar)
                },
                metric: metric.rawValue)
        case .year(let year):
            // Months not begun yet keep their bar, empty.
            let end = yearEnd(year, now, calendar)
            let bars = (0..<12).map { month in
                spanUntil(
                    monthStart(year, month, calendar), monthStart(year, month + 1, calendar), end, calendar)
            }
            return StatsQuery(
                period: yearSpan(year, end: end, calendar),
                previous: yearSpan(year - 1, end: nil, calendar),
                bars: bars,
                metric: metric.rawValue)
        case .all:
            return StatsQuery(
                period: nil,
                previous: nil,
                bars: years(now, firstYear, calendar).map { year in
                    yearSpan(year, end: yearEnd(year, now, calendar), calendar)
                },
                metric: metric.rawValue)
        }
    }

    /// One label per bar of `query`: the day of the month for "weeks", the
    /// month for a year, the year for "all".
    static func barLabels(_ period: StatsPeriod, now: Date, firstYear: Int?, calendar: Calendar) -> [String] {
        switch period {
        case .weeks: weekDays(now, calendar).map { String(calendar.component(.day, from: $0)) }
        case .year: StatsTexts.months
        case .all: years(now, firstYear, calendar).map(String.init)
        }
    }

    /// The year of `calendar` a time in milliseconds falls in.
    static func year(of ms: Int64, calendar: Calendar) -> Int {
        calendar.component(.year, from: Date(timeIntervalSince1970: Double(ms) / 1000))
    }

    /// Whether the year shown can move `by` years: "‹" is possible while
    /// `year > firstYear`, "›" while `year < current year`. Only a year steps.
    static func canStep(_ period: StatsPeriod, by: Int, now: Date, firstYear: Int?, calendar: Calendar) -> Bool {
        guard case .year(let year) = period else { return false }
        let target = year + by
        return years(now, firstYear, calendar).contains(target)
    }

    // MARK: - Bounds

    /// Calendar day of `date` as "YYYY-MM-DD".
    private static func dayOf(_ date: Date, _ calendar: Calendar) -> String {
        let parts = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }

    private static func ms(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }

    private static func span(_ from: Date, _ to: Date, _ calendar: Calendar) -> StatsSpan {
        StatsSpan(fromMs: ms(from), toMs: ms(to), fromDay: dayOf(from, calendar), toDay: dayOf(to, calendar))
    }

    /// Start of the day `offset` days after the day of `date`.
    private static func dayStart(_ date: Date, _ offset: Int, _ calendar: Calendar) -> Date {
        // Adding days to the start of a day of the Gregorian calendar always has an answer.
        calendar.date(byAdding: .day, value: offset, to: calendar.startOfDay(for: date))!
    }

    /// Start of month `month` of `year`, counted from 0 for January; 12 is
    /// January of the year after.
    private static func monthStart(_ year: Int, _ month: Int, _ calendar: Calendar) -> Date {
        let january = calendar.date(from: DateComponents(year: year, month: 1, day: 1))!
        return calendar.date(byAdding: .month, value: month, to: january)!
    }

    /// Like `span`, with both ends no later than `end`: a span that would
    /// begin after it is empty (`from == to == end`).
    private static func spanUntil(_ from: Date, _ to: Date, _ end: Date, _ calendar: Calendar) -> StatsSpan {
        span(min(from, end), min(to, end), calendar)
    }

    /// Where the statistics of `year` end: tomorrow's start of day for the
    /// current year, so that a section dated in the future does not count,
    /// else the end of the year.
    private static func yearEnd(_ year: Int, _ now: Date, _ calendar: Calendar) -> Date {
        year == calendar.component(.year, from: now) ? dayStart(now, 1, calendar) : monthStart(year, 12, calendar)
    }

    private static func yearSpan(_ year: Int, end: Date?, _ calendar: Calendar) -> StatsSpan {
        let from = monthStart(year, 0, calendar)
        let to = monthStart(year, 12, calendar)
        return end.map { spanUntil(from, to, $0, calendar) } ?? span(from, to, calendar)
    }

    /// The years of "all": from `firstYear` to the current one; only the
    /// current one if `firstYear` is later or missing.
    private static func years(_ now: Date, _ firstYear: Int?, _ calendar: Calendar) -> [Int] {
        let current = calendar.component(.year, from: now)
        let first = firstYear.flatMap { $0 <= current ? $0 : nil } ?? current
        return Array(first...current)
    }

    /// The first day of each bar of "weeks", oldest first.
    private static func weekDays(_ now: Date, _ calendar: Calendar) -> [Date] {
        (1 - weeksDays...0).map { dayStart(now, $0, calendar) }
    }
}
