import CoreLocation
import SwiftUI

struct MapScreen: View {
    @ObservedObject var controller: MapController
    @ObservedObject var plan: PlanController
    @ObservedObject var regions: RegionsController
    @ObservedObject var search: SearchController
    @ObservedObject var routeHere: RouteHereFlow
    @ObservedObject var recording: RecordingController
    @ObservedObject var tracks: TracksController
    @ObservedObject var guide: GuideController
    @ObservedObject var media: MediaController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sync: SyncController
    @ObservedObject var sheet: SheetModel
    /// Not observed: only the views that show its figures redraw with them, once a second.
    let trip: TripController
    /// Not observed: the statistics page observes it.
    let stats: StatsController
    /// Not observed: the tab "Packen" and the packing pages observe it.
    let pack: PackController
    /// Not observed: the way in, the hint and the message pages observe it.
    let messages: MessagesController
    /// Not observed: the bar and the message pages observe it.
    let live: LiveController
    let start: AppStart.Ready
    /// Not observed: asked when a notice of a message comes or is tapped.
    let pages: OpenPages
    /// Hears of the notices of messages.
    let delegate: AppDelegate
    /// An account is signed in on this iPhone.
    let signedIn: () -> Bool

    /// How long the sheet takes to come up at the start; a page presented before is dropped.
    private static let sheetSettles = 0.5

    /// The search takes the room of the switch while it shows more than its field.
    private var searchIsOpen: Bool { search.inUse }

    /// A recording or the guidance runs: the tiles of the trip count.
    private var tripRunning: Bool {
        recording.active || guide.active
    }

    /// The sheet shows the tab "Karten".
    private var mapsTabOpen: Bool {
        sheet.step == .full && sheet.tab == .maps
            && !SheetLayout.showsTour(selected: tracks.selected != nil, overTour: sheet.overTour)
    }

    private var chrome: MapChrome {
        SheetLayout.chrome(
            step: sheet.step, searchOpen: searchIsOpen, recording: recording.active,
            voiceRunning: media.voiceRecording)
    }

    var body: some View {
        ZStack(alignment: .top) {
            MapView(controller: controller)
                .ignoresSafeArea()
            VStack(spacing: 8) {
                // At the top step it stands in the sheet, as the hint.
                if sheet.step != .full { LiveStrip() }
                SearchBar(
                    search: search, flow: routeHere, location: controller.location,
                    sendTo: { what in sheet.sendTo = what })
                    .background(GeometryReader { geometry in
                        let bottom = geometry.frame(in: .global).maxY
                        Color.clear
                            .onAppear { search.topInset = Double(bottom) }
                            .onChange(of: bottom) { search.topInset = Double($0) }
                    })
                // At the top step the sheet shows the hint itself.
                if sheet.step != .full {
                    MessageHintRow(messages: messages, open: openChat)
                }
                if chrome.modeSwitch {
                    MapModeSwitch(plan: plan)
                }
                if let point = routeHere.point {
                    MapPointCard(
                        flow: routeHere, location: controller.location, point: point,
                        sendTo: { what in sheet.sendTo = what })
                }
                LocationBlockedNotice(location: controller.location)
                if let turn = guide.info?.turn {
                    TurnBanner(info: turn)
                }
                GuideBar(guide: guide)
                if let message = guide.message {
                    Notice(text: message, warning: true)
                        .onTapGesture { guide.message = nil }
                }
                if recording.active {
                    if case .recording = tracks.selectedSection, let section = tracks.recordingSection {
                        RecordingSectionCard(tracks: tracks, media: media, sync: sync, section: section)
                    }
                } else if recording.choosingActivity {
                    StartRecordingPanel(recording: recording)
                } else if let track = recording.ended {
                    SaveTrackPanel(recording: recording, track: track)
                        .id(track.id)
                }
                if let notice = recording.notice {
                    Notice(text: notice)
                        .accessibilityIdentifier("recording-notice")
                        .onTapGesture { recording.notice = nil }
                }
                if let message = recording.message {
                    Notice(text: message, warning: true)
                        .onTapGesture { recording.message = nil }
                }
                if let message = media.message {
                    Notice(text: message, warning: true)
                        .onTapGesture { media.message = nil }
                }
                if let permission = media.blocked {
                    PermissionNotice(permission: permission) { media.blocked = nil }
                }
                if let message = tracks.message {
                    Notice(text: message, warning: true)
                        .onTapGesture { tracks.message = nil }
                }
                if let leg = plan.straightLineLeg {
                    StraightLineOffer(plan: plan, leg: leg)
                }
                if regions.installed.isEmpty {
                    NoRegionHint { sheet.open(.maps) }
                }
                ForEach(start.failedImports, id: \.self) { failure in
                    Notice(text: failure, warning: true)
                }
                if let hint = controller.locationHint {
                    Notice(text: hint)
                        .accessibilityIdentifier("location-hint")
                        .onTapGesture { controller.locationHint = nil }
                }
                if let message = controller.message {
                    Notice(text: message, warning: true)
                        .onTapGesture { controller.message = nil }
                }
                // The tab "Karten" shows it itself.
                if let message = regions.error, !mapsTabOpen {
                    Notice(text: message, warning: true)
                        .onTapGesture { regions.error = nil }
                }
                if let message = plan.message {
                    Notice(text: message, warning: true)
                        .accessibilityIdentifier("plan-message")
                        .onTapGesture { plan.message = nil }
                }
            }
            .padding()
            // The outer reader keeps the safe area and so knows its bottom inset; the inner one
            // reaches the bottom edge of the screen, from where `SheetLayout.bottomInset` counts.
            GeometryReader { outer in
                let safeAreaBottom = outer.safeAreaInsets.bottom
                GeometryReader { geometry in
                    VStack(alignment: .trailing, spacing: ZG.Space.s3) {
                        MapSideColumn(
                            controller: controller, media: media, messages: messages, chrome: chrome,
                            openMessages: { sheet.messagesShown = true })
                        // At the full step the sheet itself carries the row while a voice note runs.
                        if chrome.mediaRow && sheet.step != .full {
                            MediaRow(media: media)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.bottom, SheetLayout.bottomInset(
                        step: sheet.step, halfHeight: sheet.halfHeight, safeAreaBottom: safeAreaBottom))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                    .animation(.easeOut(duration: 0.2), value: sheet.step)
                    // This reader reaches the bottom edge, not the top: the screen is it and the top inset.
                    .onAppear { sheet.setScreenHeight(geometry.size.height + outer.safeAreaInsets.top) }
                    .onChange(of: geometry.size.height) { height in
                        sheet.setScreenHeight(height + outer.safeAreaInsets.top)
                    }
                }
                .ignoresSafeArea(edges: .bottom)
            }
            if start.options.selftest {
                SelfTestStatus(
                    controller: controller, plan: plan, regions: regions, guide: guide, recording: recording,
                    tracks: tracks, media: media, transfer: transfer, sheet: sheet, start: start)
            }
        }
        // The hits and the chosen one must not end up behind a raised sheet.
        .onChange(of: searchIsOpen) { open in
            if open { sheet.collapse() }
        }
        .onChange(of: search.selected) { selected in
            if selected != nil { sheet.collapse() }
        }
        // The tiles count while a recording or the guidance runs; one that begins shows them.
        .onAppear {
            trip.setRunning(tripRunning)
            if tripRunning { sheet.tripStarted() }
        }
        .onChange(of: tripRunning) { running in
            trip.setRunning(running)
            if running { sheet.tripStarted() }
        }
        // Always there, like the sheet of Apple Maps; the map stays usable beside it.
        .sheet(isPresented: .constant(true)) {
            TrailSheet(
                plan: plan, regions: regions, tracks: tracks, guide: guide, media: media, transfer: transfer,
                sync: sync, sheet: sheet, recording: recording, trip: trip, map: controller, stats: stats,
                pack: pack, messages: messages, live: live, routeHere: offerWay, showPerson: showPerson)
                .presentationDetents(sheet.detents, selection: $sheet.detent)
                .presentationBackgroundInteraction(.enabled(upThrough: sheet.halfDetent))
                // At the middle step a swipe scrolls its content (down to "Speichern") instead
                // of drawing the sheet up to the tabs; the grabber still moves it.
                .presentationContentInteraction(sheet.step == .half ? .scrolls : .automatic)
                .presentationDragIndicator(.visible)
                .interactiveDismissDisabled()
                .preferredColorScheme(controller.dark ? .dark : .light)
                // The pages a tapped notice opens are presented from it.
                .onAppear(perform: noticesReady)
        }
        // A tapped notice may have waited for the voice note.
        .onChange(of: media.voiceRecording) { running in
            if !running { pages.recheck() }
        }
        .preferredColorScheme(controller.dark ? .dark : .light)
    }

    /// "Route hierher" in a conversation: the place on the map with its card.
    private func offerWay(to at: CLLocationCoordinate2D) {
        show(at)
        routeHere.offer(at)
    }

    /// "Auf Karte" at the name of somebody who sends the live position: where they are now.
    private func showPerson(_ user: String) {
        // They may have ended while the messages closed.
        guard let person = live.people.first(where: { $0.user == user }) else { return }
        // The card of another place could cover them.
        routeHere.dismiss()
        show(LiveOverlay.coordinate(person))
    }

    /// Brings a place to the middle of the map, with nothing before it.
    private func show(_ at: CLLocationCoordinate2D) {
        search.close()
        sheet.collapse()
        // Following would take the map away again.
        guide.following = false
        controller.mapView.setCenter(at, zoomLevel: max(controller.mapView.zoomLevel, 14), animated: false)
    }

    /// A tapped hint: its conversation over the sheet.
    private func openChat(_ peer: String) {
        messages.open(peer: peer)
        sheet.messagesShown = true
    }

    /// The list of conversations over the sheet; a draft stays.
    private func openList() {
        if messages.openPeer != nil { messages.closeChat() }
        sheet.messagesShown = true
    }

    /// From now on taps on notices open here, once the sheet stands.
    private func noticesReady() {
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.sheetSettles) { [self] in
            delegate.attachNotices(open: openTapped, presents: presentsNotice)
        }
    }

    /// A tapped notice of a message: once no page is in the way, its conversation, or
    /// the list. An account signed out meanwhile has nothing to show.
    private func openTapped(_ tap: WakeTap) {
        pages.whenFree { [self] in
            // A turn later: the page that closed for it may still be finishing.
            DispatchQueue.main.async { [self] in
                guard signedIn() else { return }
                switch tap {
                case .chat(let peer): openChat(peer)
                case .list: openList()
                }
            }
        }
    }

    /// Whether a notice of `peer` shows while Trail is in front. A conversation can be
    /// seen only with no page over it, the hint only with no page at all.
    private func presentsNotice(_ peer: String?) -> Bool {
        WakeNotices.presents(
            peer: peer, openPeer: pages.coversChat ? nil : messages.openPeer, hintVisible: !pages.coversHint)
    }
}

/// A leg without a route can be joined by a straight line, but only on request.
private struct StraightLineOffer: View {
    @ObservedObject var plan: PlanController
    let leg: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(plan.straightLineText(leg: leg))
                .font(.callout)
                .accessibilityIdentifier("route-straight-text")
            Button("Als gerade Linie verbinden") { plan.connectStraight(leg: leg) }
                .buttonStyle(ZGButtonStyle(.primary))
                .accessibilityIdentifier("route-straight")
        }
        .padding(12)
        .frame(maxWidth: 480, alignment: .leading)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
    }
}

/// Shown while no region is on the iPhone: where to get one.
private struct NoRegionHint: View {
    let open: () -> Void

    var body: some View {
        VStack(spacing: 8) {
            Text("Noch keine Region installiert. Lade eine vom Desktop im Heimnetz.")
                .font(.callout)
                .accessibilityIdentifier("no-region-hint")
            Button("Regionen laden", action: open)
                .buttonStyle(ZGButtonStyle(.primary))
                .accessibilityIdentifier("regions-hint-open")
        }
        .padding(12)
        .frame(maxWidth: 480)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
    }
}

/// Recording or guiding without the permission to locate: nothing would come in.
private struct LocationBlockedNotice: View {
    @ObservedObject var location: LocationService

    var body: some View {
        if location.blocked {
            Notice(text: LocationService.blockedHint, warning: true)
                .accessibilityIdentifier("location-blocked")
        }
    }
}

/// A short text over the map.
struct Notice: View {
    let text: String
    var warning = false
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let label = Text(text)
            .font(.callout)
            .foregroundStyle(warning ? Color.white : Color.primary)
            .padding(12)
            .frame(maxWidth: 480)
        if warning {
            // A deeper red in the dark look keeps white text at 7:1.
            label.background(
                colorScheme == .dark ? Color(red: 0.66, green: 0.06, blue: 0.07) : Color.red.opacity(0.85),
                in: RoundedRectangle(cornerRadius: 12))
        } else {
            label.panelBackground(in: RoundedRectangle(cornerRadius: 12))
        }
    }
}

/// What the UI tests read: an invisible element whose accessibility value is
/// `rendered=<0|1> served=<n> failed=<n> …`, refreshed while the app runs.
private struct SelfTestStatus: View {
    @ObservedObject var controller: MapController
    @ObservedObject var plan: PlanController
    @ObservedObject var regions: RegionsController
    @ObservedObject var guide: GuideController
    @ObservedObject var recording: RecordingController
    @ObservedObject var tracks: TracksController
    @ObservedObject var media: MediaController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sheet: SheetModel
    let start: AppStart.Ready

    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.25)) { _ in
            Color.clear
                .frame(width: 1, height: 1)
                .accessibilityElement()
                .accessibilityIdentifier("map-status")
                .accessibilityLabel("Kartenstatus")
                .accessibilityValue(status)
        }
        .allowsHitTesting(false)
        // Also on the console, to read the measurements from a device:
        // xcrun devicectl device process launch --console --device <id> de.zeibig.zerogrid.trail -- -selftest
        .onChange(of: controller.rendered) { rendered in
            if rendered { print("selftest: \(status)") }
        }
        // And after each computed route, for `plan_ms` when planning by hand.
        .onChange(of: plan.planning) { planning in
            if !planning { print("selftest: \(status)") }
        }
    }

    private var status: String {
        let stats = TileURLProtocol.stats
        var parts = [
            "rendered=\(controller.rendered ? 1 : 0)",
            "served=\(stats.served)",
            "empty=\(stats.empty)",
            "failed=\(stats.failed + controller.loadFailures)",
            "base=\(controller.base.rawValue)",
            "dark=\(controller.dark ? 1 : 0)",
            "relief=\(controller.reliefVisibleOnMap ? 1 : 0)",
            "bounds=\(controller.bounds == nil ? 0 : 1)",
        ]
        parts += regions.status
        let centre = controller.mapView.centerCoordinate
        parts.append(String(format: "zoom=%.2f", controller.mapView.zoomLevel))
        parts.append(String(format: "center=%.5f,%.5f", centre.latitude, centre.longitude))
        if let slope = controller.slopeOpacityOnMap {
            parts.append(String(format: "slope=%.2f", slope))
        }
        if controller.rendered {
            parts.append("contours=\(controller.contoursOnMap)")
        }
        parts.append("import_failed=\(start.failedImports.count)")
        parts.append(String(format: "import_ms=%.0f", start.importSeconds * 1000))
        if let rendered = controller.firstRenderedAfter {
            parts.append(String(format: "rendered_ms=%.0f", rendered * 1000))
        }
        parts += plan.status
        if let info = guide.info {
            parts.append("guide=\(info.phase)")
            parts.append("deviation=\(info.deviation)")
            parts.append("way_back=\(controller.guide.wayBackDrawn ? 1 : 0)")
        } else {
            parts.append("guide=off")
        }
        parts.append("following=\(guide.following ? 1 : 0)")
        parts.append("heading=\(controller.headingOnMap.map { String(format: "%.0f", $0) } ?? "-")")
        parts.append("mode=\(plan.mode.rawValue)")
        parts.append("sheet=\(sheet.step.name)")
        parts.append("section=\(tracks.selectedSection?.status ?? "-")")
        parts.append("export=\(tracks.exportStatus)")
        let middles = controller.tracks.trackMiddles
        if !middles.isEmpty {
            parts.append("track_section_xy=\(controller.screenPoints(of: middles))")
        }
        if let last = controller.tracks.recording.last(where: { !$0.isEmpty }) {
            parts.append("recording_xy=\(controller.screenPoints(of: [last[last.count / 2]]))")
        }
        if recording.active {
            parts.append("recording_sections=\(recording.sectionCount)")
            parts.append("resting=\(recording.info.resting ? 1 : 0)")
            parts.append("media=\(recording.mediaCount)")
        }
        parts.append("media_files=\(media.fileCount)")
        parts.append("library=\(media.librarySaved)")
        parts.append("shots=\(media.shotsTaken)")
        parts.append("voice=\(media.voiceRecording ? 1 : 0)")
        parts.append("paired=\(transfer.base == nil ? 0 : 1)")
        parts.append("source=\(regions.source.isEmpty ? "-" : regions.source)")
        parts.append("sending=\(transfer.sending ? 1 : 0)")
        let waypoints = plan.request.waypoints.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) }
        if let first = waypoints.first {
            parts.append("waypoint_xy=\(controller.screenPoints(of: waypoints))")
            parts.append(String(format: "start=%.5f,%.5f", first.latitude, first.longitude))
        }
        // Only of the stand-in: where somebody really is belongs in no status and on no console.
        if start.options.liveFakes {
            parts.append("people_xy=\(controller.screenPoints(of: controller.live.coordinates))")
        }
        if !start.options.project.isEmpty {
            let places = start.options.project.map { CLLocationCoordinate2D(latitude: $0[0], longitude: $0[1]) }
            parts.append("project=\(controller.screenPoints(of: places))")
        }
        return parts.joined(separator: " ")
    }
}

/// On the map, always: what a tap does. "Wegpunkte setzen" sets waypoints,
/// "Abschnitte bearbeiten" chooses legs of the route and sections of a track.
struct MapModeSwitch: View {
    @ObservedObject var plan: PlanController

    var body: some View {
        HStack(spacing: 0) {
            segment(.waypoints, title: "Wegpunkte", symbol: "mappin.and.ellipse", label: "Wegpunkte setzen")
            segment(.sections, title: "Abschnitte", symbol: "scissors", label: "Abschnitte bearbeiten")
        }
        .frame(maxWidth: 360)
        .panelBackground(in: RoundedRectangle(cornerRadius: 10))
    }

    private func segment(_ mode: MapMode, title: String, symbol: String, label: String) -> some View {
        let selected = plan.mode == mode
        return Button {
            plan.mode = mode
        } label: {
            Label(title, systemImage: symbol)
                .font(.callout.weight(selected ? .semibold : .regular))
                .foregroundStyle(selected ? ZG.Color.onAccent : Color.primary)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
                .padding(.horizontal, 10)
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(selected ? ZG.Color.accent : Color.clear, in: RoundedRectangle(cornerRadius: 10))
        }
        .accessibilityIdentifier("mode-\(mode.rawValue)")
        .accessibilityLabel(label)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// The chosen section of the recording that runs, with its photos and notes,
/// which can be changed here ("Abschnitte bearbeiten" is on while it shows).
private struct RecordingSectionCard: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var media: MediaController
    @ObservedObject var sync: SyncController
    let section: TrackSection
    @StateObject private var player = VoicePlayer()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            header
            if let view = tracks.recordingView {
                let index = Int(section.index)
                MediaList(
                    tracks: tracks, media: media, sync: sync, player: player, trackId: view.summary.id,
                    items: TracksController.media(of: view, section: index), section: index, editing: true)
            }
        }
        .padding(12)
        .frame(maxWidth: 480)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("recording-section")
        .onDisappear { player.stop() }
    }

    private var header: some View {
        HStack(spacing: 8) {
            Text(text)
                .font(.callout)
                .lineLimit(2)
                .minimumScaleFactor(0.8)
                .accessibilityIdentifier("recording-section-text")
            Spacer(minLength: 0)
            Button {
                tracks.select(nil)
            } label: {
                Image(systemName: "xmark")
                    .frame(width: 32, height: 32)
            }
            .accessibilityIdentifier("recording-section-close")
            .accessibilityLabel("Auswahl aufheben")
        }
    }

    private var text: String {
        let time = "\(TracksController.time(section.startMs))–\(TracksController.time(section.endMs))"
        if section.rest { return "Rast \(time)" }
        var parts = ["Abschnitt \(section.index + 1)", Activity.name(section.activity), time,
                     Format.distance(section.distanceM), Format.hours(section.movingS)]
        if let ascent = section.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        return parts.joined(separator: " · ")
    }
}
