import Foundation

/// A figure of the trip page, one of up to six tiles.
enum TripTile: String, CaseIterable {
    case speed, avgSpeed, elevation, ascent, descent, distance, time, movingTime, toDestination, arrival, clock

    var title: String {
        switch self {
        case .speed: return "Tempo"
        case .avgSpeed: return "Ø Tempo"
        case .elevation: return "Höhe"
        case .ascent: return "Aufstieg"
        case .descent: return "Abstieg"
        case .distance: return "Strecke"
        case .time: return "Zeit"
        case .movingTime: return "Zeit in Bewegung"
        case .toDestination: return "Noch bis Ziel"
        case .arrival: return "Ankunft etwa"
        case .clock: return "Uhrzeit"
        }
    }

    static let defaults: [TripTile] = [.speed, .elevation, .ascent, .avgSpeed, .distance, .toDestination]
    static let maxCount = 6
    static let storageKey = "trip.tiles"

    /// The tiles of a stored value: only a list of strings counts; unknown and
    /// repeated ones fall away, after six it is cut; nothing left gives the defaults.
    static func parse(_ stored: Any?) -> [TripTile] {
        guard let names = stored as? [String] else { return defaults }
        var tiles: [TripTile] = []
        for name in names {
            guard let tile = TripTile(rawValue: name), !tiles.contains(tile) else { continue }
            tiles.append(tile)
            if tiles.count == maxCount { break }
        }
        return tiles.isEmpty ? defaults : tiles
    }

    static func load(_ defaults: UserDefaults) -> [TripTile] {
        parse(defaults.object(forKey: storageKey))
    }

    static func save(_ tiles: [TripTile], _ defaults: UserDefaults) {
        defaults.set(tiles.map(\.rawValue), forKey: storageKey)
    }

    /// The figure and its unit; "–" where the value is missing. Without a
    /// trip (`source == "none"`) the figures that sum up one are missing.
    func text(_ info: TripInfo, now: Date, zone: TimeZone) -> (value: String, unit: String) {
        let missing = (value: "–", unit: "")
        let running = info.source != "none"
        switch self {
        case .speed:
            guard let speed = info.speedMps else { return missing }
            return (Format.kmhNumber(speed), "km/h")
        case .avgSpeed:
            guard running, let speed = info.avgMovingSpeedMps else { return missing }
            return (Format.kmhNumber(speed), "km/h")
        case .elevation:
            guard let metres = info.eleM else { return missing }
            return (Format.metresNumber(metres), "m")
        case .ascent:
            guard running, let metres = info.ascentM else { return missing }
            return (Format.metresNumber(metres), "m")
        case .descent:
            guard running, let metres = info.descentM else { return missing }
            return (Format.metresNumber(metres), "m")
        case .distance:
            guard running else { return missing }
            return Format.distanceParts(info.distanceM)
        case .time:
            guard running else { return missing }
            return Format.hoursParts(info.elapsedS)
        case .movingTime:
            guard running else { return missing }
            return Format.hoursParts(info.movingS)
        case .toDestination:
            guard let metres = info.toDestinationM else { return missing }
            return Format.distanceParts(metres)
        case .arrival:
            guard let ms = info.arrivalMs else { return missing }
            return (TripTile.clockText(Date(timeIntervalSince1970: Double(ms) / 1000), zone), "")
        case .clock:
            return (TripTile.clockText(now, zone), "")
        }
    }

    private static func clockText(_ date: Date, _ zone: TimeZone) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = zone
        formatter.dateFormat = "HH:mm"
        return formatter.string(from: date)
    }
}
