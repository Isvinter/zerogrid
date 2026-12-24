import CoreLocation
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
/// and the controls; the trip figures or the route; and the tabs with the
/// saved routes, the tours, the maps, the packing lists and the settings,
/// with only the guidance above them while it runs.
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
    /// Not observed: only the views that show its figures redraw with them, once a second.
    let trip: TripController
    /// Not observed: the page "Darstellung" and `LookSliders` observe it.
    let map: MapController
    /// Not observed: the statistics page observes it.
    let stats: StatsController
    /// Not observed: the tab "Packen", `PackPresenter` and the packing pages observe it.
    let pack: PackController
    /// Not observed: the hint, `MessagesPresenter` and the message pages observe it.
    let messages: MessagesController
    /// Not observed: the message pages observe it.
    let live: LiveController
    /// Not observed: the conversations and the bar observe it.
    let calls: CallController
    /// Not observed: the row and the page "Körperdaten" observe it.
    let bodyData: BodyController
    /// Shows a place of a message on the map and offers the way there.
    let routeHere: (CLLocationCoordinate2D) -> Void
    /// Shows somebody who sends the live position on the map.
    let showPerson: (String) -> Void
    @Environment(\.verticalSizeClass) private var heightClass
    @State private var showingRemoteRoutes = false
    @State private var showingStatistics = false
    /// The tour of a record tapped on the statistics page, opened once the page is gone.
    @State private var statisticsTour: String?
    /// The packing page shown over the sheet; one place for all of them, also for
    /// the list opened from the tab "Routen" and from the tab "Packen".
    @State private var packPage: PackPage?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if coversLiveBar { LiveStrip() }
            // The map, which shows the hint below the top step, is covered here.
            if sheet.step == .full {
                MessageHintRow(messages: messages) { peer in
                    messages.open(peer: peer)
                    sheet.messagesShown = true
                }
            }
            // The notice of the tours, which the map would show below the covering sheet.
            if let message = tracks.message, SheetLayout.tracksMessageInSheet(step: sheet.step) {
                Notice(text: message, warning: true)
                    .accessibilityIdentifier("tracks-message")
                    .onTapGesture { tracks.message = nil }
            }
            switch SheetLayout.top(step: sheet.step, guiding: guide.info != nil || guide.arrived) {
            case .summary:
                SheetSummary(plan: plan, guide: guide, recording: recording, trip: trip)
            case .guide:
                // The map with its bar is covered here.
                if let turn = guide.info?.turn {
                    TurnBanner(info: turn)
                }
                GuideBar(guide: guide, inSheet: true)
            case .none:
                EmptyView()
            }
            if sheet.step != .collapsed {
                stepContent
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 22)
        .frame(maxHeight: .infinity, alignment: .top)
        // A voice note that runs keeps its row while the sheet covers the map, so that "Stopp" stays in
        // reach: lowest, below the bar of the chosen photos.
        .safeAreaInset(edge: .bottom) {
            let voiceRow = sheet.step == .full && fullStepChrome.mediaRow
            if choosingPhotosShown || voiceRow {
                VStack(spacing: ZG.Space.s2) {
                    if choosingPhotosShown { PhotoChoiceBar(tracks: tracks) }
                    if voiceRow { MediaRow(media: media) }
                }
                .padding(.horizontal, 12)
                .padding(.bottom, ZG.Space.s2)
            }
        }
        .overlay(alignment: .top) { stepMarker }
        .modifier(WaypointMenu(plan: plan, guide: guide))
        .modifier(MediaPresenter(media: media, tracks: tracks, messages: messages))
        .modifier(SendToPresenter(messages: messages, what: $sheet.sendTo))
        // "An Base senden" without a pairing: the way there is "Verbindungen". The tour stays
        // chosen below it and is sent with the next tap.
        .onChange(of: transfer.wantsPairing) { wanted in
            guard wanted else { return }
            transfer.wantsPairing = false
            sheet.openSettings(.connections)
        }
        .sheet(isPresented: $showingRemoteRoutes) {
            RemoteRoutesList(plan: plan)
                .openPage(.look)
        }
        // The tour opens only after the page went: opening moves this sheet to its middle step.
        .sheet(
            isPresented: $showingStatistics,
            onDismiss: {
                guard let id = statisticsTour else { return }
                statisticsTour = nil
                // A tour that is gone: its notice shows on the map, which the full sheet would cover.
                if !tracks.open(id: id) { sheet.collapse() }
            }
        ) {
            StatsView(stats: stats) { id in statisticsTour = id }
                .openPage(.look)
        }
        .modifier(PackPresenter(pack: pack, page: $packPage))
        .modifier(
            MessagesPresenter(
                messages: messages, shown: $sheet.messagesShown,
                tools: MessageTools(
                    map: map, media: media, tracks: tracks, plan: plan, sync: sync, live: live, calls: calls),
                toAccount: { sheet.openSettings(.account) },
                openTour: openTour,
                // The planned route stays as it is.
                openRoute: { id in
                    sheet.reveal(route: id)
                    plan.refreshRoutes()
                },
                routeHere: routeHere,
                showPerson: showPerson))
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
                // Closed below a tab a link drew up: that tab and its page stay.
                if !sheet.overTour { sheet.open(.tours) }
            } else {
                sheet.showTour()
                sheet.detent = sheet.halfDetent
            }
        }
    }

    /// The bar over the map is covered: at the top step, and on an iPhone on its side,
    /// where iOS 27 lets the sheet cover the whole screen at every step.
    private var coversLiveBar: Bool {
        sheet.step == .full || heightClass == .compact
    }

    /// "Öffnen" in a conversation. A tour that does not open: its notice shows on the map,
    /// which the full sheet would cover.
    private func openTour(_ id: String) {
        if tracks.open(id: id), tracks.selected?.summary.id == id {
            // Chosen already, it does not change, and the sheet would stay where it is.
            sheet.detent = sheet.halfDetent
        } else {
            sheet.collapse()
        }
    }

    /// What the half and the full step show below the summary or the guidance.
    @ViewBuilder private var stepContent: some View {
        if SheetLayout.showsTour(selected: tracks.selected != nil, overTour: sheet.overTour),
            let track = tracks.selected
        {
            List {
                TrackDetailView(
                    tracks: tracks, media: media, transfer: transfer, sync: sync, track: track,
                    sendTo: { what in sheet.sendTo = what })
                    .listRowSeparator(.hidden)
            }
            .listStyle(.plain)
            .padding(.horizontal, -12)
        } else if sheet.step == .half {
            halfStep
        } else {
            SheetTabs(
                plan: plan, regions: regions, tracks: tracks, transfer: transfer, sheet: sheet,
                recording: recording, trip: trip, map: map,
                fromDesktop: { showingRemoteRoutes = true },
                showStatistics: { showingStatistics = true },
                pack: pack,
                showPack: { page in packPage = page },
                openPackList: { route, name in
                    pack.open(route: route, name: name)
                    packPage = .list
                },
                bodyData: bodyData)
        }
    }

    /// "Unterwegs" while a recording or the guidance runs, and "Route".
    @ViewBuilder private var halfStep: some View {
        let pages = SheetLayout.halfPages(recording: recording.active, guiding: guide.active)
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
                RoutePanel(plan: plan, presets: plan.presets, map: map)
                    .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .padding(.horizontal, -12)
    }

    /// "Auswählen" runs in the tour the sheet shows, at its middle or its top step.
    private var choosingPhotosShown: Bool {
        tracks.choosingPhotos && sheet.step != .collapsed
            && SheetLayout.showsTour(selected: tracks.selected != nil, overTour: sheet.overTour)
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
}
