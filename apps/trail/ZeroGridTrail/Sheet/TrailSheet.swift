import SwiftUI

extension SheetStep {
    /// The name the tests read in `sheet-step` and in the status.
    var name: String {
        switch self {
        case .collapsed: return "collapsed"
        case .half: return "half"
        case .full: return "full"
        }
    }
}

/// The area below the map that can be pulled up, in three steps: the summary
/// and the controls; the trip figures or the route; and all of it with the
/// saved routes and tours.
struct TrailSheet: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var regions: RegionsController
    @ObservedObject var tracks: TracksController
    @ObservedObject var guide: GuideController
    @ObservedObject var media: MediaController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sync: SyncController
    @ObservedObject var sheet: SheetModel
    @ObservedObject var recording: RecordingController
    @ObservedObject var trip: TripController
    @ObservedObject var map: MapController
    @State private var showingRemoteRoutes = false
    /// Where the sheet stood before a way into "Karten" or "Einstellungen" drew it up;
    /// nil while it has not moved from its start at the lower step.
    @State private var detentBeforeBridge: PresentationDetent?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SheetSummary(plan: plan, guide: guide, recording: recording, trip: trip)
            if sheet.step != .collapsed {
                stepContent
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 22)
        .frame(maxHeight: .infinity, alignment: .top)
        // A voice note that runs keeps its row while the sheet covers the map, so that "Stopp" stays in reach.
        .safeAreaInset(edge: .bottom) {
            if sheet.step == .full && fullStepChrome.mediaRow {
                MediaRow(media: media)
                    .padding(.horizontal, 12)
                    .padding(.bottom, ZG.Space.s2)
            }
        }
        .overlay(alignment: .top) { stepMarker }
        .modifier(WaypointMenu(plan: plan, guide: guide))
        .modifier(MediaPresenter(media: media, tracks: tracks))
        // From here, because the map already presents this sheet; until the tabs "Karten"
        // and "Einstellungen" take their place.
        .sheet(isPresented: $regions.showing) {
            RegionsScreen(regions: regions, transfer: transfer)
        }
        .modifier(SettingsPresenter(regions: regions, transfer: transfer, overRegions: false))
        .onChange(of: sheet.detent) { detent in
            if !Self.bridged(sheet.tab) { detentBeforeBridge = detent }
        }
        .onChange(of: sheet.tab) { tab in openBridged(tab) }
        // "An Base senden" without a pairing: the way there is "Verbindungen".
        .onChange(of: transfer.wantsPairing) { wanted in
            guard wanted else { return }
            transfer.wantsPairing = false
            sheet.openSettings(.connections)
        }
        .sheet(isPresented: $showingRemoteRoutes) {
            RemoteRoutesList(plan: plan)
        }
        .onAppear {
            plan.onLoaded = {
                sheet.collapse()
                // The map shows the loaded route; following would take it away again.
                guide.following = false
            }
        }
        .onChange(of: plan.request) { _ in plan.notice = nil }
        // Presented here: the sheet covers whatever the map would present.
        .confirmationDialog(
            "Was wählen?",
            isPresented: Binding(get: { plan.ambiguousTap != nil }, set: { if !$0 { plan.ambiguousTap = nil } }),
            presenting: plan.ambiguousTap
        ) { tap in
            Button("Teilstück der Route") { plan.chooseLeg(tap.leg) }
            Button("Abschnitt des Tracks") { tracks.select(tap.section) }
            Button("Abbrechen", role: .cancel) {}
        }
        // The map shows the track above the sheet at its middle step; then back to the list.
        .onChange(of: tracks.selected?.summary.id) { id in
            if id == nil {
                sheet.open(.tours)
            } else {
                sheet.detent = .medium
            }
        }
    }

    /// What the half and the full step show below the summary.
    @ViewBuilder private var stepContent: some View {
        if let track = tracks.selected {
            List {
                TrackDetailView(tracks: tracks, media: media, transfer: transfer, sync: sync, track: track)
                    .listRowSeparator(.hidden)
            }
            .listStyle(.plain)
            .padding(.horizontal, -12)
        } else if sheet.step == .half {
            halfStep
        } else {
            fullStep
        }
    }

    /// "Unterwegs" while a recording or the guidance runs, "Route" as far as there is one.
    @ViewBuilder private var halfStep: some View {
        let pages = SheetLayout.halfPages(recording: recording.active, guiding: guide.active, hasRoute: plan.plan != nil)
        let page = SheetLayout.halfPage(wanted: sheet.half, pages: pages)
        if pages.count > 1 {
            SegmentedBar(
                pages.map { ($0, $0.title) },
                selection: Binding(get: { page }, set: { sheet.half = $0 }),
                identifier: { "half-\($0.rawValue)" })
        }
        List {
            switch page {
            case .trip:
                TripPanel(trip: trip, recording: recording, guide: guide, sheet: sheet)
                    .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 12, trailing: 12))
                    .listRowSeparator(.hidden)
            case .route:
                RoutePanel(plan: plan)
                    .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .padding(.horizontal, -12)
    }

    /// Until the tabs come: the route, the saved lists and, for the time being, the
    /// controls the map lost.
    private var fullStep: some View {
        // A list, for the swipe actions of the saved routes.
        List {
            Section {
                RoutePanel(plan: plan)
                    .listRowSeparator(.hidden)
            }
            SavedLists(
                plan: plan, regions: regions, tracks: tracks, transfer: transfer,
                openRegions: { sheet.open(.maps) }
            ) {
                showingRemoteRoutes = true
            }
            // Temporary until the tab "Einstellungen" (task 6).
            TemporarySettingsSection(controller: map, recording: recording) { sheet.openSettings(nil) }
        }
        .listStyle(.plain)
        .padding(.horizontal, -12)
    }

    /// At the full step only a voice note that runs keeps the row of the media.
    private var fullStepChrome: MapChrome {
        SheetLayout.chrome(
            step: sheet.step, searchOpen: false, recording: recording.active, voiceRunning: media.voiceRecording)
    }

    /// Invisible: the step of the sheet, for the tests.
    private var stepMarker: some View {
        Color.clear
            .frame(width: 1, height: 1)
            .accessibilityElement()
            .accessibilityIdentifier("sheet-step")
            .accessibilityLabel("Stufe des Blatts")
            .accessibilityValue(sheet.step.name)
            .allowsHitTesting(false)
    }

    // MARK: The bridge to the sheets "Regionen" and "Einstellungen"

    // Until the tabs "Karten" (task 5) and "Einstellungen" (task 6) exist, a way into them
    // opens the sheets of today, and the model goes back to where it stood.

    private static func bridged(_ tab: SheetTab) -> Bool {
        tab == .maps || tab == .settings
    }

    private func openBridged(_ tab: SheetTab) {
        guard Self.bridged(tab) else { return }
        if tab == .maps {
            regions.showing = true
        } else {
            regions.openSettings(sheet.settingsPath.first)
        }
        sheet.tab = .routes
        sheet.settingsPath = []
        sheet.detent = detentBeforeBridge ?? SheetModel.collapsed
    }
}
