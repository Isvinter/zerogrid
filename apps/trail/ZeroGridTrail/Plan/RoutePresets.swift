import Combine
import Foundation

/// The choice of ways each sport starts with ("Wegewahl" in the settings): per profile only
/// the values that differ from the core's defaults. Kept on this iPhone, not synchronised.
/// A route carries its own values, so a change here never reaches one that is there.
@MainActor
final class RoutePresets: ObservableObject {
    static let storageKey = "routePresets"

    /// Per profile, per key of a setting; as read, so possibly out of the ranges of the core.
    @Published private(set) var values: [String: [String: Double]]
    /// A preset of the profile changed.
    var onChanged: ((_ profile: String) -> Void)?
    private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        values = Self.read(defaults.object(forKey: Self.storageKey))
    }

    /// Back to the presets of a first start; for the UI tests.
    nonisolated static func resetSettings(_ defaults: UserDefaults = .standard) {
        defaults.removeObject(forKey: storageKey)
    }

    /// Only what differs from the core's default; unknown keys dropped, values clamped to the spec.
    func options(for profile: String, specs: [OptionInfo]) -> [String: Double] {
        guard let stored = values[profile] else { return [:] }
        var options: [String: Double] = [:]
        for spec in specs {
            guard let value = stored[spec.key].map({ Self.clamp($0, spec) }), !Self.isDefault(value, spec) else {
                continue
            }
            options[spec.key] = value
        }
        return options
    }

    /// The default removes the entry.
    func set(_ value: Double, for spec: OptionInfo, profile: String) {
        let value = Self.clamp(value, spec)
        var stored = values[profile] ?? [:]
        stored[spec.key] = Self.isDefault(value, spec) ? nil : value
        values[profile] = stored.isEmpty ? nil : stored
        save()
        onChanged?(profile)
    }

    func reset(_ profile: String) {
        values[profile] = nil
        save()
        onChanged?(profile)
    }

    /// The options of a leg differ from the preset; a missing value is the core's default.
    static func differs(_ options: [String: Double], preset: [String: Double], specs: [OptionInfo]) -> Bool {
        specs.contains { spec in
            abs((options[spec.key] ?? spec.default) - (preset[spec.key] ?? spec.default)) > tolerance
        }
    }

    /// "Standard" or "Angepasst: MTB, Wandern", in the given order.
    static func summary(_ names: [String]) -> String {
        names.isEmpty ? "Standard" : "Angepasst: \(names.joined(separator: ", "))"
    }

    /// Below this two values are the same; a slider's steps may leave a little rest.
    private static let tolerance = 1e-9

    private static func isDefault(_ value: Double, _ spec: OptionInfo) -> Bool {
        abs(value - spec.default) <= tolerance
    }

    private static func clamp(_ value: Double, _ spec: OptionInfo) -> Double {
        min(max(value, spec.min), spec.max)
    }

    /// What is stored, without everything that is not a number per key per profile.
    private static func read(_ stored: Any?) -> [String: [String: Double]] {
        guard let profiles = stored as? [String: Any] else { return [:] }
        var values: [String: [String: Double]] = [:]
        for (profile, entry) in profiles {
            guard let entry = entry as? [String: Any] else { continue }
            var options: [String: Double] = [:]
            for (key, value) in entry {
                if let number = value as? Double, number.isFinite { options[key] = number }
            }
            if !options.isEmpty { values[profile] = options }
        }
        return values
    }

    private func save() {
        defaults.set(values, forKey: Self.storageKey)
    }
}
