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
        rows += energyRows(track.energy)
        return rows
    }

    /// The rows "Energie" and, below it without a label, what the number means; none where the tour has no
    /// such line. They need no points: the page shows them while the points are still at the server too.
    static func energyRows(_ energy: TourEnergyInfo) -> [(String, String)] {
        guard let line = EnergyTexts.line(energy) else { return [] }
        var rows = [(energyLabel, line.main)]
        if let sub = line.sub { rows.append(("", sub)) }
        return rows
    }

    /// The energy of one section for its row ("ca. 120 kcal"); nil for a rest, a section without a value
    /// and one the energy has no entry for.
    static func sectionEnergy(_ track: TrackView, _ section: TrackSection) -> String? {
        guard let position = track.sections.firstIndex(where: { $0.index == section.index }),
            track.energy.sections.indices.contains(position)
        else { return nil }
        return EnergyTexts.section(track.energy.sections[position])
    }

    /// The label of the energy row; the page makes that row a button while body data are missing.
    static let energyLabel = "Energie"

    private static func speed(_ metresPerSecond: Double) -> String {
        "\(Format.kmhNumber(metresPerSecond)) km/h"
    }

    /// "a / b"; "–" for one that is missing, nothing if both are.
    private static func pair(_ first: String?, _ second: String?) -> String? {
        guard first != nil || second != nil else { return nil }
        return "\(first ?? "–") / \(second ?? "–")"
    }
}
