import Foundation

/// A note under the name of a region.
enum RegionMark: Equatable {
    case hidden, updateAvailable

    var text: String {
        switch self {
        case .hidden: return "ausgeblendet"
        case .updateAvailable: return "neuere Version verfügbar"
        }
    }
}

enum RegionAction: Equatable { case update, hide, unhide, delete, load, cancel }

/// What the row of a region shows: a note, a control in the row itself and
/// the actions behind its menu.
struct RegionRowView: Equatable {
    let mark: RegionMark?
    let inRow: RegionAction?
    let actions: [RegionAction]
}

enum RegionRow {
    /// A region on the phone.
    static func installed(enabled: Bool, updateAvailable: Bool, downloading: Bool) -> RegionRowView {
        let mark: RegionMark? = !enabled ? .hidden : (updateAvailable ? .updateAvailable : nil)
        if downloading { return RegionRowView(mark: mark, inRow: .cancel, actions: []) }
        var actions: [RegionAction] = []
        if updateAvailable { actions.append(.update) }
        actions.append(enabled ? .hide : .unhide)
        actions.append(.delete)
        return RegionRowView(mark: mark, inRow: nil, actions: actions)
    }

    /// A region Base offers.
    static func offered(downloading: Bool) -> RegionRowView {
        RegionRowView(mark: nil, inRow: downloading ? .cancel : nil, actions: downloading ? [] : [.load])
    }
}
