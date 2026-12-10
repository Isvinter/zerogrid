import Foundation

/// The texts of the statistics page, in the German of Base (`statistics.*` in
/// `apps/base/ui/src/i18n/de.ts`, composed as `apps/base/ui/src/stats-view.ts`
/// does). The core computes every number; this only picks and formats.
enum StatsTexts {
    /// Short month names under the bars of a year.
    static let months = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"]

    /// The small line of the period before: "davor: …" for four weeks,
    /// "2025: …" for a year, none for everything.
    static func previousNote(_ period: StatsPeriod, value: String) -> String? {
        switch period {
        case .weeks: "davor: \(value)"
        case .year(let year): "\(year - 1): \(value)"
        case .all: nil
        }
    }

    /// The drawn value of a bar: seconds, metres or metres.
    static func barValue(_ bar: StatsBar, metric: StatsMetric) -> Double {
        switch metric {
        case .time: bar.movingS
        case .distance: bar.distanceM
        case .ascent: bar.ascentM
        }
    }

    /// The height a bar is drawn with, in the unit the page shows: hours,
    /// kilometres or metres, so that the steps of the value axis are round
    /// numbers of that unit. A conversion for drawing, not a statistic.
    static func chartValue(_ bar: StatsBar, metric: StatsMetric) -> Double {
        switch metric {
        case .time: bar.movingS / 3600
        case .distance: bar.distanceM / 1000
        case .ascent: bar.ascentM
        }
    }

    /// A step of the value axis, given in the unit of `chartValue`: "1:30 h", "12,5 km", "400 m".
    static func axisText(_ value: Double, metric: StatsMetric) -> String {
        switch metric {
        case .time: Format.hours(value * 3600)
        case .distance: Format.totalKilometres(value * 1000)
        case .ascent: Format.elevation(value)
        }
    }

    /// The page has nothing to show: the account has no tour at all (no first
    /// tour, no record) and none waits for its values. A tour without any
    /// positive value still counts, so that the periods stay to choose.
    static func isEmpty(_ stats: TourStats) -> Bool {
        stats.firstTourMs == nil && stats.records.isEmpty && stats.waiting == 0
    }

    /// The value of a bar as text, for the accessibility value.
    static func barText(_ bar: StatsBar, metric: StatsMetric) -> String {
        let value = barValue(bar, metric: metric)
        return switch metric {
        case .time: Format.hours(value)
        case .distance: Format.totalKilometres(value)
        case .ascent: Format.elevation(value)
        }
    }

    /// The line under a sport: "2:05 h · 123 km · ↑ 1.210 m · ↓ 1.180 m".
    static func sportFacts(_ row: StatsSport) -> String {
        "\(Format.hours(row.movingS)) · \(Format.totalKilometres(row.distanceM))"
            + " · ↑ \(Format.elevation(row.ascentM)) · ↓ \(Format.elevation(row.descentM))"
    }

    /// The width of a sport's bar, 0...1, relative to the first row: the core
    /// sorted the rows by `metric`, largest first. 0 if the first has nothing.
    static func sportShare(_ row: StatsSport, of rows: [StatsSport], metric: StatsMetric) -> Double {
        guard let first = rows.first else { return 0 }
        let largest = sportValue(first, metric: metric)
        let value = sportValue(row, metric: metric)
        guard largest > 0, largest.isFinite, value > 0, value.isFinite else { return 0 }
        return min(value / largest, 1)
    }

    /// "Längste Tour" over all sports, "Rad: längste Tour" for one.
    static func recordTitle(_ record: StatsRecord) -> String {
        guard let activity = record.activity else {
            return switch record.kind {
            case "longest_tour": "Längste Tour"
            case "most_ascent": "Meiste Höhenmeter"
            case "longest_moving": "Längste Zeit in Bewegung"
            case "highest_point": "Höchster Punkt"
            case "top_speed": "Höchstgeschwindigkeit"
            default: record.kind
            }
        }
        let what = switch record.kind {
        case "longest_tour": "längste Tour"
        case "most_ascent": "meiste Höhenmeter"
        case "longest_moving": "längste Zeit in Bewegung"
        case "highest_point": "höchster Punkt"
        case "top_speed": "Höchstgeschwindigkeit"
        default: record.kind
        }
        return "\(Activity.name(activity)): \(what)"
    }

    /// The value of a record in the unit of its kind.
    static func recordValue(_ record: StatsRecord) -> String {
        switch record.kind {
        case "longest_tour": Format.distance(record.value)
        case "most_ascent", "highest_point": Format.elevation(record.value)
        case "longest_moving": Format.hours(record.value)
        case "top_speed": "\(Format.kmhNumber(record.value)) km/h"
        default: Format.whole(record.value)
        }
    }

    /// The tour of a record: its name, else the date of its start, else "Tour".
    static func recordName(_ record: StatsRecord, date: (Int64) -> String) -> String {
        if let name = record.name, !name.trimmingCharacters(in: .whitespaces).isEmpty { return name }
        return record.startedMs.map(date) ?? "Tour"
    }

    /// A step of a ladder: "10.000 Höhenmeter", "500 km", "100 km Rad".
    static func ladderName(_ milestone: StatsMilestone, value: Double) -> String {
        switch milestone.ladder {
        case "ascent": "\(Format.whole(value)) Höhenmeter"
        case "distance_of": "\(Format.whole(value / 1000)) km \(Activity.name(milestone.activity ?? "other"))"
        default: "\(Format.whole(value / 1000)) km"
        }
    }

    /// The highest step reached: "✓ 10.000 Höhenmeter · 12.03.2026", without
    /// the date if the core does not know it; nil if none is reached.
    static func milestoneReached(_ milestone: StatsMilestone, date: (Int64) -> String) -> String? {
        guard let reached = milestone.reached else { return nil }
        let what = ladderName(milestone, value: reached)
        return milestone.reachedAtMs.map { "✓ \(what) · \(date($0))" } ?? "✓ \(what)"
    }

    /// The next step and what is still missing, as the core computed it:
    /// "500 km – noch 1,2 km"; nil above the last step.
    static func milestoneNext(_ milestone: StatsMilestone) -> String? {
        guard let next = milestone.next, let remaining = milestone.remaining else { return nil }
        let rest = milestone.ladder == "ascent"
            ? Format.elevation(remaining) : Format.totalKilometres(remaining)
        return "\(ladderName(milestone, value: next)) – noch \(rest)"
    }

    /// The tours whose values are not computed yet; nil if there are none.
    static func waiting(_ count: UInt32) -> String? {
        switch count {
        case 0: nil
        case 1: "1 Tour wird noch berechnet"
        default: "\(count) Touren werden noch berechnet"
        }
    }

    private static func sportValue(_ row: StatsSport, metric: StatsMetric) -> Double {
        switch metric {
        case .time: row.movingS
        case .distance: row.distanceM
        case .ascent: row.ascentM
        }
    }
}
