import Foundation

/// The figures of a stored tour as rows of the page of the tour: two values in one row where they belong together.
enum TourFacts {
    static func rows(_ track: TrackView) -> [(String, String)] {
        let summary = track.summary
        var rows = [
            ("Aktivität", Activity.name(summary.activity)),
            ("Start", TracksController.date(summary.startedMs)),
            ("Distanz", Format.distance(summary.distanceM)),
            ("Gesamt / in Bewegung", "\(Format.hours(track.elapsedS)) / \(Format.hours(summary.movingS))"),
        ]
        if let pair = pair(summary.ascentM.map(Format.elevation), track.descentM.map(Format.elevation)) {
            rows.append(("Aufstieg / Abstieg", pair))
        }
        if let pair = pair(track.avgMovingSpeedMps.map(speed), track.maxSpeedMps.map(speed)) {
            rows.append(("Ø / Höchsttempo", pair))
        }
        if let top = track.maxEleM { rows.append(("Höchster Punkt", Format.elevation(top))) }
        return rows
    }

    private static func speed(_ metresPerSecond: Double) -> String {
        "\(Format.kmhNumber(metresPerSecond)) km/h"
    }

    /// "a / b"; "–" for one that is missing, nothing if both are.
    private static func pair(_ first: String?, _ second: String?) -> String? {
        guard first != nil || second != nil else { return nil }
        return "\(first ?? "–") / \(second ?? "–")"
    }
}
