import CoreGraphics
import SwiftUI

/// How far the sheet is drawn up.
enum SheetStep { case collapsed, half, full }

/// The tabs of the sheet at the full step. The tab of the settings is called "Optionen", so
/// that its word fits beside the others; its page keeps the title "Einstellungen".
enum SheetTab: String, CaseIterable {
    case routes, tours, maps, pack, settings

    var title: String {
        switch self {
        case .routes: return "Routen"
        case .tours: return "Touren"
        case .maps: return "Karten"
        case .pack: return "Packen"
        case .settings: return "Optionen"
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

/// What stands above the content of the sheet: below the top step the summary with the
/// controls; at the top step the guidance while it runs, else nothing.
enum SheetTop { case summary, guide, none }

/// What sits on the map besides the sheet.
struct MapChrome: Equatable {
    /// The switch "Wegpunkte setzen".
    let waypointToggle: Bool
    let mediaRow: Bool
    let camera: Bool
    let locationButton: Bool
    /// The way to the messages, with the count of unread ones.
    let messages: Bool
}

/// The rules of what the sheet and the map show at which step.
enum SheetLayout {
    static let collapsedHeight: CGFloat = 132

    /// The pages of the half step: the trip while a recording or the guidance runs, and always
    /// the route, whose page also holds the sliders of the map.
    static func halfPages(recording: Bool, guiding: Bool) -> [HalfPage] {
        recording || guiding ? [.trip, .route] : [.route]
    }

    /// The top step leaves its room to the tabs; only the guidance stays, since the map is covered.
    /// `guiding` also holds while "Ziel erreicht" shows.
    static func top(step: SheetStep, guiding: Bool) -> SheetTop {
        guard step == .full else { return .summary }
        return guiding ? .guide : .none
    }

    /// `wanted` if it is there, else the first page.
    static func halfPage(wanted: HalfPage, pages: [HalfPage]) -> HalfPage {
        pages.contains(wanted) ? wanted : (pages.first ?? .route)
    }

    static func chrome(step: SheetStep, searchOpen: Bool, recording: Bool, voiceRunning: Bool) -> MapChrome {
        let open = step != .full && !searchOpen
        return MapChrome(
            waypointToggle: open,
            mediaRow: recording && (open || voiceRunning),
            camera: !recording && open,
            locationButton: step != .full,
            messages: step != .full)
    }

    /// The notice of the tours stands in the sheet at its top step, which covers the map;
    /// below it, on the map. Never in both.
    static func tracksMessageInSheet(step: SheetStep) -> Bool {
        step == .full
    }

    /// The step shows the chosen tour, unless a link drew the tabs up over it.
    static func showsTour(selected: Bool, overTour: Bool) -> Bool {
        selected && !overTour
    }

    /// The height of the half step: a little under half the screen. A height of its own and not
    /// `.medium`, whose height iOS decides: the row above the sheet must know where its edge is.
    static func halfHeight(screenHeight: CGFloat) -> CGFloat {
        (screenHeight * 0.45).rounded()
    }

    /// Distance from the bottom of the screen to the lower edge of what sits above the sheet.
    /// A height detent does not count the bottom safe area, so a step stands `safeAreaBottom`
    /// higher than its height.
    static func bottomInset(step: SheetStep, halfHeight: CGFloat, safeAreaBottom: CGFloat) -> CGFloat {
        switch step {
        case .collapsed: return collapsedHeight + 10 + safeAreaBottom
        case .half, .full: return halfHeight + 10 + safeAreaBottom
        }
    }

    /// Bottom padding for fitting a route or hits into view: the lower step, its
    /// bottom safe area on iPhones with a home indicator (34 pt) and a gap.
    static let fitBottom: CGFloat = collapsedHeight + 58
}

/// Where the sheet stands and what it shows.
@MainActor
final class SheetModel: ObservableObject {
    @Published var detent: PresentationDetent {
        // Below the top step the chosen tour shows again.
        didSet {
            guard detent != .large else { return }
            overTour = false
            revealRoute = nil
        }
    }
    @Published var tab: SheetTab = .routes {
        didSet { if tab != .routes { revealRoute = nil } }
    }
    @Published var half: HalfPage = .route
    @Published var settingsPath: [SettingsPage] = [] {
        // Gone back from "Körperdaten" (or the path replaced): its unsaved draft goes. A tab change or a
        // lowered sheet keeps the path and the draft.
        didSet { if oldValue.contains(.body) && !settingsPath.contains(.body) { onBodyPageLeft?() } }
    }
    /// The page "Körperdaten" left the navigation path of the settings.
    var onBodyPageLeft: (() -> Void)?
    /// The message pages are presented over the sheet.
    @Published var messagesShown = false
    /// What "Senden an …" is open for; its sheet stands over this one.
    @Published var sendTo: SendWhat?
    /// The route whose row the tab "Routen" is to open, until it did (`takeRevealRoute`).
    @Published private(set) var revealRoute: String?
    /// A link drew the tabs up over the chosen tour, which stays chosen.
    @Published private(set) var overTour = false

    static let collapsed = PresentationDetent.height(SheetLayout.collapsedHeight)
    /// The height of the half step; the map sets it from the screen before the sheet gets there.
    @Published private(set) var halfHeight = SheetLayout.halfHeight(screenHeight: 844)

    var halfDetent: PresentationDetent { .height(halfHeight) }
    var detents: Set<PresentationDetent> { [Self.collapsed, halfDetent, .large] }

    /// Fits the half step to the screen; not while the sheet stands there.
    func setScreenHeight(_ height: CGFloat) {
        let new = SheetLayout.halfHeight(screenHeight: height)
        guard new != halfHeight, step != .half else { return }
        halfHeight = new
    }

    init(detent: PresentationDetent = SheetModel.collapsed) {
        self.detent = detent
    }

    var step: SheetStep {
        if detent == .large { return .full }
        if detent == halfDetent { return .half }
        return .collapsed
    }

    /// Draws the sheet up to `tab`; the settings show their overview.
    func open(_ tab: SheetTab) {
        self.tab = tab
        if tab == .settings { settingsPath = [] }
        revealRoute = nil
        overTour = true
        detent = .large
    }

    /// Draws the sheet up to the row of the saved route `id`.
    func reveal(route id: String) {
        open(.routes)
        revealRoute = id
    }

    /// The route whose row is to open, once, and only if it is in the list: one just taken
    /// over may come there a moment later.
    func takeRevealRoute(among ids: [String]) -> String? {
        guard let id = revealRoute, ids.contains(id) else { return nil }
        revealRoute = nil
        return id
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
