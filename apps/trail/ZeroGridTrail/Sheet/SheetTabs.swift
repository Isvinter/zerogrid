import SwiftUI

/// The top step of the sheet: the bar of the four tabs and, below it, the
/// list of the one chosen.
struct SheetTabs: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var regions: RegionsController
    @ObservedObject var tracks: TracksController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sheet: SheetModel
    @ObservedObject var recording: RecordingController
    @ObservedObject var map: MapController
    /// Opens the list of Base's routes.
    let fromDesktop: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SegmentedBar(
                SheetTab.allCases.map { ($0, $0.title) },
                selection: $sheet.tab,
                identifier: { "tab-\($0.rawValue)" })
            Group {
                switch sheet.tab {
                case .routes:
                    RoutesTab(plan: plan, account: regions.account, fromDesktop: fromDesktop)
                case .tours:
                    ToursList(tracks: tracks, transfer: transfer)
                case .maps:
                    MapsTab(regions: regions, sheet: sheet)
                case .settings:
                    // Until task 6 fills this tab: the controls the map lost, and the way
                    // to "Konto" and "Verbindungen" in the sheet of today.
                    List {
                        TemporarySettingsSection(controller: map, recording: recording) {
                            regions.openSettings(nil)
                        }
                    }
                    .listStyle(.plain)
                }
            }
            .padding(.horizontal, -12)
        }
    }
}
