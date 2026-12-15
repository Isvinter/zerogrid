import Foundation

// The decisions behind the views of the live position, apart from them so that they can
// be tested: whom to send to, what stands at a name, and where the labels on the map go.

/// What is chosen on the page that starts the live position.
struct LiveChoice {
    private(set) var chosen: Set<String>
    var duration = LiveDuration.hour

    /// `peer`: the other of the conversation it is started from. `running`: who gets what
    /// is sent already, which a start replaces.
    init(peer: String?, running: [String]) {
        chosen = Set(running).union(peer.map { [$0] } ?? [])
    }

    mutating func toggle(_ id: String) {
        if chosen.remove(id) == nil { chosen.insert(id) }
    }

    /// Those chosen who stand on the page, in its order: nobody gets it unseen.
    func recipients(among contacts: [MessageContact]) -> [String] {
        contacts.filter { $0.listed && chosen.contains($0.id) }.map(\.id)
    }
}

/// What the button at the name of somebody who sends the live position tells.
enum LiveAtName: Equatable {
    case position(LivePositionInfo)
    /// They began, but no position has arrived yet.
    case begun(untilMs: Int64?)

    /// Nil while `peer` sends nothing. `messages`: their conversation.
    init?(of peer: String, people: [LivePositionInfo], messages: [MessageInfo], now: Date) {
        if let person = people.first(where: { $0.user == peer }) {
            self = .position(person)
            return
        }
        let nowMs = Int64(now.timeIntervalSince1970 * 1000)
        for message in messages.reversed() where !message.fromMe {
            guard case .live(begins: true, let untilMs, running: true)? = message.attachment else { continue }
            // The conversation may have been read before it ran out.
            if untilMs.map({ $0 > nowMs }) ?? true {
                self = .begun(untilMs: untilMs)
                return
            }
        }
        return nil
    }
}

/// A person on the map, in points: the dot and how wide its label is.
struct LiveMark {
    let at: CGPoint
    let radius: CGFloat
    let width: CGFloat
}

/// Where the labels of the dots stand, and which dot a finger means.
enum LiveSigns {
    static let radius: CGFloat = 16
    /// Of the one whose card shows.
    static let chosenRadius: CGFloat = 20
    static let labelHeight: CGFloat = 22
    private static let gap: CGFloat = 4
    /// How far beside a dot a finger still counts as on it.
    private static let reach: CGFloat = 8
    private static let longestName = 20

    static func label(of mark: LiveMark, above: Bool) -> CGRect {
        let distance = mark.radius + gap
        return CGRect(
            x: mark.at.x - mark.width / 2,
            y: above ? mark.at.y - distance - labelHeight : mark.at.y + distance,
            width: mark.width, height: labelHeight)
    }

    private static func dot(_ mark: LiveMark) -> CGRect {
        CGRect(
            x: mark.at.x - mark.radius, y: mark.at.y - mark.radius, width: 2 * mark.radius, height: 2 * mark.radius)
    }

    /// Edges that only touch do not count.
    private static func overlap(_ a: CGRect, _ b: CGRect) -> Bool {
        a.minX < b.maxX && b.minX < a.maxX && a.minY < b.maxY && b.minY < a.maxY
    }

    /// A label stands below its dot; above it where it would lie on somebody further down.
    static func above(_ marks: [LiveMark]) -> [Bool] {
        marks.enumerated().map { index, mark in
            let label = label(of: mark, above: false)
            return marks.enumerated().contains { other, lower in
                // At the same height only one of the two gives way.
                guard lower.at.y > mark.at.y || (lower.at.y == mark.at.y && other > index) else { return false }
                return overlap(label, dot(lower)) || overlap(label, Self.label(of: lower, above: false))
            }
        }
    }

    /// The person under a finger: the nearest dot within reach, else a label.
    static func hit(_ point: CGPoint, _ marks: [LiveMark]) -> Int? {
        var best: (index: Int, distance: CGFloat)?
        for (index, mark) in marks.enumerated() {
            let (dx, dy) = (point.x - mark.at.x, point.y - mark.at.y)
            let distance = (dx * dx + dy * dy).squareRoot()
            if distance <= mark.radius + reach, distance < (best?.distance ?? .infinity) {
                best = (index, distance)
            }
        }
        if let best { return best.index }
        return zip(marks, above(marks)).enumerated().first { label(of: $1.0, above: $1.1).contains(point) }?.offset
    }

    /// A name for the label: an overlong one would cover the map.
    static func short(_ name: String) -> String {
        name.count > longestName ? "\(name.prefix(longestName - 1))…" : name
    }
}
