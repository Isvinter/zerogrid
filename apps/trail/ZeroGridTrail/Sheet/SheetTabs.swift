import SwiftUI

/// The top step of the sheet: the bar of the five tabs and, below it, the
/// list of the one chosen.
struct SheetTabs: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var regions: RegionsController
    @ObservedObject var tracks: TracksController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sheet: SheetModel
    /// Not observed here, like `trip` and `map`: the pages of the settings observe them.
    let recording: RecordingController
    let trip: TripController
    let map: MapController
    /// Opens the list of Base's routes.
    let fromDesktop: () -> Void
    /// Opens the page "Statistik" of the tours.
    let showStatistics: () -> Void
    /// Not observed here: the tab "Packen" observes it.
    let pack: PackController
    /// Opens a page of the packing pages: the lists, the gear or the modules.
    let showPack: (PackPage) -> Void
    /// Opens the packing list of a route (id, name), from "Routen".
    let openPackList: (_ route: String, _ name: String) -> Void
    /// Not observed here: the row and the page "Körperdaten" observe it.
    let bodyData: BodyController

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SegmentedBar(
                SheetTab.allCases.map { ($0, $0.title) },
                selection: $sheet.tab,
                identifier: { "tab-\($0.rawValue)" })
            Group {
                switch sheet.tab {
                case .routes:
                    RoutesTab(
                        plan: plan, sheet: sheet, account: regions.account, fromDesktop: fromDesktop,
                        openPackList: openPackList)
                case .tours:
                    ToursList(tracks: tracks, transfer: transfer, showStatistics: showStatistics)
                case .maps:
                    MapsTab(regions: regions, sheet: sheet)
                case .pack:
                    PackTab(pack: pack, show: showPack)
                case .settings:
                    // Its own stack, which scrolls its pages itself.
                    SettingsScreen(
                        sheet: sheet, regions: regions, transfer: transfer, map: map, recording: recording,
                        trip: trip, profiles: plan.profiles, presets: plan.presets, bodyData: bodyData)
                }
            }
            .padding(.horizontal, -12)
        }
    }
}
