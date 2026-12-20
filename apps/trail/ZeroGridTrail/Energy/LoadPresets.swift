import Foundation

/// The extra load last given on a tour, remembered per activity so the next
/// tour of that activity starts with it. Only the number of grams is kept.
struct LoadPresets {
    private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    private static func key(_ activity: String) -> String { "energy.load.\(activity)" }

    /// The remembered grams of an activity, `nil` if there are none.
    func grams(for activity: String) -> UInt32? {
        guard let stored = defaults.object(forKey: Self.key(activity)) as? Int, stored > 0,
              let grams = UInt32(exactly: stored) else { return nil }
        return grams
    }

    /// Remembers the grams of an activity; `nil` or 0 forgets them.
    func remember(_ grams: UInt32?, for activity: String) {
        guard let grams, grams > 0 else {
            defaults.removeObject(forKey: Self.key(activity))
            return
        }
        defaults.set(Int(grams), forKey: Self.key(activity))
    }
}
