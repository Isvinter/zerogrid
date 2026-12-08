import CoreGraphics
import SwiftUI

/// How far the sheet is drawn up.
enum SheetStep { case collapsed, half, full }

/// The tabs of the sheet at the full step.
enum SheetTab: String, CaseIterable {
    case routes, tours, maps, settings

    var title: String {
        switch self {
        case .routes: return "Routen"
        case .tours: return "Touren"
        case .maps: return "Karten"
        case .settings: return "Einstellungen"
        }
    }
}

/// The pages of the sheet at the half step.
enum HalfPage: String {
    case trip, route

    var title: String {
        switch self {
        case .trip: return "Unterwegs"
        case .route: return "Route"
        }
    }
}

/// What sits on the map besides the sheet.
struct MapChrome: Equatable {
    let modeSwitch: Bool
    let mediaRow: Bool
    let camera: Bool
    let locationButton: Bool
}

/// The rules of what the sheet and the map show at which step.
enum SheetLayout {
    static let collapsedHeight: CGFloat = 132

    /// The pages of the half step: the trip while a recording or the guidance
    /// runs, the route as far as there is one.
    static func halfPages(recording: Bool, guiding: Bool, hasRoute: Bool) -> [HalfPage] {
        if recording || guiding { return hasRoute ? [.trip, .route] : [.trip] }
        return [.route]
    }

    /// `wanted` if it is there, else the first page.
    static func halfPage(wanted: HalfPage, pages: [HalfPage]) -> HalfPage {
        pages.contains(wanted) ? wanted : (pages.first ?? .route)
    }

    static func chrome(step: SheetStep, searchOpen: Bool, recording: Bool, voiceRunning: Bool) -> MapChrome {
        let open = step != .full && !searchOpen
        return MapChrome(
            modeSwitch: open,
            mediaRow: recording && (open || voiceRunning),
            camera: !recording && open,
            locationButton: step != .full)
    }

    /// Distance from the bottom of the screen to the lower edge of what sits above the sheet.
    /// The step shows the chosen tour, unless a link drew the tabs up over it.
    static func showsTour(selected: Bool, overTour: Bool) -> Bool {
        selected && !overTour
    }

    static func bottomInset(step: SheetStep, containerHeight: CGFloat) -> CGFloat {
        switch step {
        case .collapsed: return collapsedHeight + 10
        case .half, .full: return containerHeight / 2 + 10
        }
    }
}

/// Where the sheet stands and what it shows.
@MainActor
final class SheetModel: ObservableObject {
    @Published var detent: PresentationDetent {
        // Below the top step the chosen tour shows again.
        didSet { if detent != .large { overTour = false } }
    }
    @Published var tab: SheetTab = .routes
    @Published var half: HalfPage = .route
    @Published var settingsPath: [SettingsPage] = []
    /// A link drew the tabs up over the chosen tour, which stays chosen.
    @Published private(set) var overTour = false

    static let collapsed = PresentationDetent.height(SheetLayout.collapsedHeight)
    static let detents: Set<PresentationDetent> = [collapsed, .medium, .large]

    init(detent: PresentationDetent = SheetModel.collapsed) {
        self.detent = detent
    }

    var step: SheetStep {
        if detent == .large { return .full }
        if detent == .medium { return .half }
        return .collapsed
    }

    /// Draws the sheet up to `tab`; the settings show their overview.
    func open(_ tab: SheetTab) {
        self.tab = tab
        if tab == .settings { settingsPath = [] }
        overTour = true
        detent = .large
    }

    /// Draws the sheet up to the settings, at `page` or at the overview.
    func openSettings(_ page: SettingsPage?) {
        tab = .settings
        settingsPath = page.map { [$0] } ?? []
        overTour = true
        detent = .large
    }

    /// Lowers the sheet; the tab stays.
    func collapse() {
        overTour = false
        detent = SheetModel.collapsed
    }

    /// A tour was opened: the sheet shows it, also where a link had drawn the tabs up.
    func showTour() {
        overTour = false
    }

    /// A recording or the guidance began.
    func tripStarted() {
        half = .trip
    }
}
