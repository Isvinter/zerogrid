import Foundation

/// The packing list of the route loaded when a recording ends: its backpack weight (the whole list,
/// without gear worn on the body) is added to the extra load typed in the question after the recording.
/// Nothing of it is stored; the tour keeps only the sum.
struct PackLoad: Equatable {
    let routeName: String
    let weight: PackWeight

    /// The list's weight to show; `nil` for a list without any gear.
    static func from(_ info: PackListInfo) -> PackLoad? {
        guard info.total > 0 else { return nil }
        return PackLoad(routeName: info.routeName, weight: info.weight)
    }

    /// The list of the loaded saved route; `nil` without one, without gear, or if it cannot be read.
    static func read(_ core: CoreApp) -> PackLoad? {
        guard let route = core.loadedRouteId(), let info = try? core.packList(route: route) else { return nil }
        return from(info)
    }

    var title: String { "Packliste „\(routeName)“" }

    var weightText: String { Self.kg(weight.packG) }

    /// "ohne: …" as in the packing list; `nil` if every piece has a weight.
    var missingText: String? { PackTexts.missing(weight) }

    /// What the tour carries: the list (if counted) and the typed part, in grams.
    func totalGrams(typed: UInt32?, counted: Bool) -> UInt64 {
        (counted ? weight.packG : 0) + UInt64(typed ?? 0)
    }

    /// The sum as the question shows it while typing; "–" for a field that is no number.
    func totalText(typed: String, counted: Bool) -> String {
        switch BodyInput.loadGrams(typed) {
        case .invalid: return "–"
        case .value(let grams): return Self.kg(totalGrams(typed: grams, counted: counted))
        }
    }

    private static func kg(_ grams: UInt64) -> String {
        "\(BodyInput.kgText(Double(grams) / 1000)) kg"
    }
}
