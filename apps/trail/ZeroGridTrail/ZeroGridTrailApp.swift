import Combine
import CoreLocation
import SwiftUI
import UIKit
import UserNotifications

@main
struct ZeroGridTrailApp: App {
    /// Takes Apple's token for wake-ups, and the pushes for calls.
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    init() {
        _ = AppStart.launched
        // Packages left over when the app ended while sharing one.
        TracksController.removeLeftoverPackages()
    }

    var body: some Scene {
        WindowGroup {
            // The unit tests run inside the app and bring their own core.
            if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil {
                // The accent of every control, also in the sheets presented from the tree.
                RootView(delegate: delegate)
                    .tint(ZG.Color.accent)
            }
        }
    }
}

private struct RootView: View {
    let delegate: AppDelegate

    private enum Phase {
        case starting
        case ready(
            AppStart.Ready, MapController, PlanController, RegionsController, SearchController, RouteHereFlow,
            RecordingController, TracksController, GuideController, MediaController, TransferController,
            SyncController, SheetModel, TripController, StatsController, PackController, MessagesController,
            LiveController, BodyController, CallController)
        case failed(String)
    }

    @State private var phase = Phase.starting
    /// Registers for wake-ups; nil with `-messageFakes`.
    @State private var wake: WakeController?
    /// Has the server wake this iPhone for calls; nil with `-messageFakes` and in the simulator.
    @State private var callPush: CallPush?
    /// Tidies the notices of messages; nil with `-messageFakes`.
    @State private var tidy: WakeTidy?
    /// The pages over the sheet, for the notices of messages.
    @StateObject private var pages = OpenPages()
    @Environment(\.scenePhase) private var scenePhase
    /// The account on this iPhone, for a tapped notice: nothing opens for one that went.
    @State private var account: AccountController?
    /// The page of a call, over everything else.
    @State private var callWindow: CallWindow?

    var body: some View {
        switch phase {
        case .starting:
            ProgressView("Karte wird vorbereitet …")
                .task { await start() }
        case .ready(let start, let controller, let plan, let regions, let search, let routeHere, let recording,
            let tracks, let guide, let media, let transfer, let sync, let sheet, let trip, let stats, let pack,
            let messages, let live, let bodyData, let calls):
            MapScreen(
                controller: controller, plan: plan, regions: regions, search: search, routeHere: routeHere,
                recording: recording, tracks: tracks, guide: guide, media: media, transfer: transfer, sync: sync,
                sheet: sheet, trip: trip, stats: stats, pack: pack, messages: messages, live: live,
                calls: calls, bodyData: bodyData, start: start,
                pages: pages, delegate: delegate, signedIn: { account?.status?.state == "signed_in" })
                // For the bar on every page, also on those presented over the map.
                .environment(\.liveSight, LiveSight(live: live, messages: messages))
                .environment(\.callSight, calls)
                // Every presented page tells it while it is on screen.
                .environment(\.openPages, pages)
                // For the switch on the page "Konto" and the question when the messages open.
                .environment(\.wake, wake)
                .onChange(of: scenePhase) { scene in
                    // The compass of the cone and the figures of the trip run only while the map is on screen.
                    controller.setMapVisible(scene == .active)
                    controller.location.mapOnScreen = scene != .background
                    trip.setVisible(scene == .active)
                    // An open conversation counts as read only while the app is in front.
                    messages.setAppActive(scene == .active)
                    // Where others are is asked only while the app is in front.
                    live.setMapVisible(scene == .active)
                    switch scene {
                    case .active:
                        // Not while inactive: a banner or the question for the microphone is no leaving.
                        calls.setInFront(true)
                        sync.enteredForeground()
                        // Back from the settings of the iPhone, or a registration to try again.
                        wake?.becameActive()
                        callPush?.becameActive()
                        account?.finishSignOuts()
                        // "Neue Nachricht" goes once Trail is in front; read conversations may have come.
                        tidy?.run()
                    case .background:
                        calls.setInFront(false)
                        // A send that runs gets the time iOS grants in the background, then pauses.
                        transfer.enteredBackground()
                        // The synchronisation runs in the foreground only, but own messages may still go up.
                        sync.enteredBackground()
                    default:
                        break
                    }
                    callWindow?.update()
                }
        case .failed(let message):
            Text("Die App kann nicht starten: \(message)")
                .padding()
                // iOS may have made the screen before the first unlocking, when nothing can be read.
                .onChange(of: scenePhase) { scene in
                    if scene == .active { phase = .starting }
                }
        }
    }

    private func start() async {
        // Importing a region reads all of its files; keep that off the main thread.
        let result = await Task.detached(priority: .userInitiated) {
            Result { try AppStart.run() }
        }.value
        switch result {
        case .success(let start):
            var replay: GPXReplay?
            if let path = start.options.replayGPX {
                replay = try? GPXReplay(contentsOf: URL(fileURLWithPath: path), speedUp: start.options.replaySpeed ?? 10)
            }
            let location = LocationService(core: start.host.core, manager: replay)
            let heading: HeadingProviding? = start.options.fakeHeading.map { FakeHeading(degrees: $0) }
            let map = MapController(
                core: start.host.core, location: location, bounds: start.bounds, zoom: start.options.startZoom ?? 11,
                centre: start.options.startCenter, heading: heading)
            let plan = PlanController(core: start.host.core, map: map, presets: RoutePresets())
            plan.failPlansAfter = start.options.failPlansAfter
            // Runs no round before it knows the network and the app is in the foreground.
            let sync = SyncController(
                core: start.host.core, changes: start.host.syncChanges, tours: start.host.toursChanges,
                routes: start.host.routesChanges, pack: start.host.packChanges,
                messages: start.host.messagesChanges, background: SystemBackgroundTime(name: "Nachrichten senden"))
            let account = AccountController(
                core: start.host.core, deviceName: UIDevice.current.name, sync: sync,
                standIn: start.options.accountFake
                    ? AccountStatus(
                        state: "signed_in", login: "kim", display: "Kim", server: "https://server.invalid",
                        unownedTours: 0, unownedRoutes: 0)
                    : nil)
            let regions = RegionsController(
                host: start.host, engine: start.engine, map: map, plan: plan, account: account,
                installed: start.regions, attribution: start.attribution)
            let search = SearchController(
                backend: SearchBackend(core: start.host.core), map: map.searchOverlay,
                routeFrom: { [weak location, weak plan] in
                    guard let location, let plan else { return nil }
                    return RouteFrom.live(location: location, plan: plan)
                })
            let routeHere = RouteHereFlow(
                host: LiveRouteHereHost(core: start.host.core, plan: plan, location: location))
            // A hit chosen or left: the card of a tapped place goes.
            search.onSelectionCleared = { [weak routeHere] in routeHere?.dismiss() }
            routeHere.onDone = { [weak search] in search?.routeDone() }
            map.searchOverlay.onOtherMove = { [weak search] in search?.mapMoved() }
            // A tap on a search hit opens it, in both modes; while the search is open nothing
            // else happens, so that a slip of the finger sets no point; otherwise the mode decides.
            plan.onMapTap = { [weak search, weak map, weak routeHere] at in
                if let index = map?.searchOverlay.dot(at: at) {
                    search?.tappedDot(index)
                    return true
                }
                if search?.holdsMapTaps == true { return true }
                // Somebody who sends the live position: their card, and no waypoint.
                guard let person = map?.live.hit(at: at) else { return false }
                // Not beside the card of a search hit.
                if search?.selected != nil { search?.close() }
                routeHere?.offer(MapPoint(person, now: Date(), calendar: .current))
                return true
            }
            // Also where the route or a track lies below the dot.
            map.route.standsOver = { [weak map] point in map?.live.hit(point) != nil }
            // The first waypoint of a route: the way there from the own position is offered.
            plan.onPickedTap = { [weak routeHere, weak location] at, first in
                if first && location?.knowsPosition == true {
                    routeHere?.offer(at, placed: true)
                } else {
                    routeHere?.dismiss()
                }
            }
            routeHere.onPoint = { [weak map] at in map?.route.showCursor(at) }
            routeHere.onPerson = { [weak map] user in map?.live.chosen = user }
            let haptics = SystemHaptics()
            // A finger held on the map offers the place, in both modes; not while the search is in use.
            map.route.onLongPress = { [weak search, weak routeHere] at in
                guard search?.inUse != true, routeHere?.offer(at) == true else { return false }
                haptics.turn()
                return true
            }
            let recording = RecordingController(
                core: start.host.core, location: location, changes: start.host.recordingChanges, overlay: map.tracks)
            let tracks = TracksController(
                core: start.host.core, overlay: map.tracks, recordingChanges: start.host.recordingChanges,
                bodyChanges: start.host.bodyChanges)
            // The statistics page; its values of old tours are computed in the background.
            let stats = StatsController(core: start.host.core, bodyChanges: start.host.bodyChanges)
            // New values of a pass: the energy of the open tour follows, without opening it again.
            stats.onValuesChanged = { [weak tracks] in tracks?.energyChanged() }
            // Gear, packing modules and the packing lists of the routes.
            let pack = PackController(core: start.host.core)
            // The body data for the energy of the tours: of the account, or of a device that never had one;
            // signed out there are none.
            let bodyData = BodyController(core: start.host.core, host: start.host)
            // The messages between the accounts of the server; for the UI tests a stand-in.
            weak var faked: MessagesController?
            let messages = MessagesController(
                calls: start.options.messageFakes
                    ? MessageCalls.fake(
                        attachments: start.options.messageAttachmentFakes, live: start.options.liveFakes
                    ) { faked?.messagesChanged() }
                    : MessageCalls(core: start.host.core))
            faked = messages
            // The own live position and those of others; an open card goes along with its person.
            let live = start.options.liveFakes
                ? LiveController.fake(location: location) : LiveController(host: start.host, location: location)
            live.onPeople = { [weak map, weak routeHere] people, now in
                map?.live.show(people, now: now)
                routeHere?.follow(people.map { MapPoint($0, now: now, calendar: .current) })
            }
            // The voice calls; `-messageFakes` alone has none.
            let calls: CallController
            let callPush: CallPush?
            if start.options.messageFakes {
                calls = start.options.callFakes ? .fake(incoming: start.options.callFakeIncoming) : .none()
                // The voice of the guidance and the notes leave the audio to a call, as with the real one.
                calls.onRuns = { AudioUse.shared.callRuns = $0 }
                callPush = nil
            } else {
                #if targetEnvironment(simulator)
                // Before the first connection is opened: with that WebRTC takes the audio as it is set up.
                calls = CallController(host: start.host, system: AppCallSystem(audio: CallAudio()))
                callPush = nil
                #else
                // The one a push may have made already.
                calls = delegate.callWake.controller(host: start.host)
                let core = start.host.core
                let push = CallPush(
                    register: { try core.callPushRegister(token: $0, sandbox: $1, topic: $2) },
                    unregister: { try core.callPushUnregister() }, system: delegate.callWake,
                    topic: Bundle.main.bundleIdentifier ?? "", sandbox: WakeController.sandbox)
                calls.onSupport = { [weak push] in push?.supportChanged($0) }
                calls.onNetwork = { [weak push] in push?.networkChanged() }
                delegate.callWake.attach(push)
                callPush = push
                #endif
            }
            let guide = GuideController(
                core: start.host.core, location: location, changes: start.host.guidanceChanges, overlay: map.guide,
                camera: map)
            // "Wegpunkte setzen" off: taps on the lines choose legs of the route and sections of the tracks.
            map.route.sectionHit = { [weak map] point in map?.tracks.hit(at: point) }
            map.route.onSectionTap = { [weak tracks] section in tracks?.select(section) }
            map.route.onAmbiguousTap = { [weak plan] leg, section in
                plan?.ambiguousTap = .init(leg: leg, section: section)
            }
            plan.onModeChanged = { [weak tracks] mode in tracks?.setEditing(mode == .sections) }
            // The mode of the start, "Wegpunkte setzen" off, reaches the overlay and the tracks.
            plan.applyMode()
            plan.onFreeTap = { [weak tracks] in tracks?.select(nil) }
            plan.onLegChosen = { [weak tracks] in
                if tracks?.selectedSection != nil { tracks?.select(nil) }
            }
            tracks.onWantsEditing = { [weak plan] in plan?.mode = .sections }
            tracks.onSectionChosen = { [weak plan] in plan?.selectLeg(nil) }
            // The cards offer "anhängen" only with a route: they follow it.
            plan.onRouteChanged = { [weak routeHere] in routeHere?.objectWillChange.send() }
            // Off the route: the route is planned anew from there, the old one goes.
            guide.onReroute = { [weak plan] from, next in plan?.reroute(from: from, toWaypoint: next) }
            // The cards have no "Hier starten" while the guidance runs.
            routeHere.guiding = { [weak guide] in guide?.active == true }
            routeHere.watchGuiding(guide.$info.map { $0 != nil }.eraseToAnyPublisher())
            routeHere.onStartHere = { [weak plan] in plan?.mode = .waypoints }
            routeHere.onGuide = { [weak plan, weak guide] in
                plan?.whenPlanned { guide?.startIfIdle() }
            }
            // The track just ended may be open on its page: its name, extra load and energy follow.
            recording.onTracksChanged = { [weak tracks] in
                tracks?.refresh()
                tracks?.energyChanged()
            }
            let fakes = start.options.mediaFakes
            let media = MediaController(
                core: start.host.core, camera: fakes ? FakeCamera(large: start.options.largePhoto) : CaptureCamera(),
                audio: fakes ? FakeAudio() : SystemAudio(), library: fakes ? FakeLibrary() : SystemLibrary(),
                picker: fakes ? FakeImagePicker() : SystemImagePicker(),
                permissions: fakes ? AllowingPermissions() : SystemPermissions(),
                lastFix: { [weak location] in location?.last },
                isRecording: { [weak recording] in recording?.active == true })
            // A voice note still spoken belongs to the recording that ends.
            recording.onStopping = { [weak media] in media?.endVoice() }
            // The card of a chosen section of the recording shows a new photo or note at once.
            media.onAdded = { [weak tracks, weak recording] _ in
                if let id = recording?.info.trackId { tracks?.mediaChanged(track: id) }
            }
            if fakes {
                tracks.transcriber = FakeTranscriber()
                tracks.permissions = AllowingPermissions()
            }
            let alert = DeviationAlert(
                center: UNUserNotificationCenter.current(), haptics: haptics, callRuns: { AudioUse.shared.callRuns })
            guide.haptics = haptics
            guide.announcer = TurnAnnouncer(
                center: UNUserNotificationCenter.current(), speaker: SystemSpeaker(),
                callRuns: { AudioUse.shared.callRuns })
            guide.onFirstStart = { alert.requestPermission() }
            guide.alert = alert
            plan.onRouteDrawn = { [weak guide, weak map] legs, waypoints in
                map?.guide.setRoute(legs)
                guide?.waypointCount = waypoints
            }
            if start.options.route.count == 2 {
                let ends = start.options.route.map { CLLocationCoordinate2D(latitude: $0[0], longitude: $0[1]) }
                _ = plan.startRoute(from: ends[0], to: ends[1])
            }
            let transfer = TransferController(
                core: start.host.core, deviceName: UIDevice.current.name, screen: SystemScreen(),
                background: SystemBackgroundTime(name: "Tour an Base senden"), network: LocalNetworkCheck(),
                slowProgress: start.options.slowSend)
            // What Base gets of the tracks is read anew when they change.
            tracks.onChanged = { [weak transfer] in transfer?.refresh() }
            transfer.refresh()
            if let code = start.options.pairCode {
                Task {
                    await transfer.pair(code)
                    // As after a scan: the core stored the address of this Base.
                    regions.reloadSources()
                }
            }
            // A tour taken over counts in the statistics, or no longer.
            tracks.onCountsChanged = { [weak stats] in stats?.toursChanged() }
            // A tour or route taken over from a message is an own one now.
            messages.onTaken = { [weak tracks, weak plan, weak stats] taken in
                guard taken.kind == "tour" else {
                    plan?.refreshRoutes()
                    return
                }
                // Also the one looked at: photos that were missing may have come.
                tracks?.toursSynced([taken.item])
                stats?.toursChanged()
                stats?.valuesMayBeStale()
            }
            // Where the sheet stands and what it shows.
            let sheet = SheetModel()
            // "Körperdaten fehlen" at a tour leads to their page; the tour stays chosen below it.
            tracks.onWantsBody = { [weak sheet] in sheet?.openSettings(.body) }
            // Gone back from "Körperdaten": what was typed there and not saved goes.
            sheet.onBodyPageLeft = { [weak bodyData] in bodyData?.dropDraft() }
            // The contacts of an account that went must not stay in view.
            let closeSendTo = { [weak sheet, weak media] in
                sheet?.sendTo = nil
                media?.sendTo = nil
            }
            // What a round took from the server shows in the lists, in the tour looked at and
            // in the planner; the signs of the tours and routes follow each round.
            // The recompute pass follows from `onSettled`, which the core tells right before
            // the tours of a round; the open statistics page shows them in any case.
            sync.onToursChanged = { [weak tracks, weak stats] ids in
                tracks?.toursSynced(ids)
                stats?.toursChanged()
            }
            // A packing list may have lost its route or got other sports; the tab names the routes.
            sync.onRoutesChanged = { [weak plan, weak pack] ids in
                plan?.routesSynced(ids)
                pack?.routesChanged(ids)
            }
            sync.onPackChanged = { [weak pack] in pack?.packChanged() }
            // Pictures still being prepared keep the synchronisation going in the background.
            messages.onSending = { [weak sync] on in sync?.sending(on) }
            sync.onMessagesChanged = { [weak messages] in messages?.messagesChanged() }
            // Wake-ups for this account; the fakes of the messages have no server to wake them.
            let wake = start.options.messageFakes
                ? nil
                : WakeController(
                    calls: WakeCalls(core: start.host.core), store: WakeStore(), system: SystemWake(),
                    topic: Bundle.main.bundleIdentifier ?? "", sandbox: WakeController.sandbox)
            // The notices of read conversations go; the counts are read after the round.
            let tidy = wake.map { _ in
                WakeTidy(
                    chats: { [core = start.host.core] in try core.messageChats() },
                    lastOkMs: { [weak sync] in sync?.status?.lastOkMs },
                    inFront: { UIApplication.shared.applicationState == .active },
                    remove: SystemWake.tidy)
            }
            tidy?.follow(messages.$openPeer.eraseToAnyPublisher())
            sync.onSettled = {
                [weak sync, weak tracks, weak plan, weak stats, weak pack, weak messages, weak wake, weak tidy,
                 weak calls, weak callPush, pages] in
                // The server ended the access; each later round says so again.
                if sync?.status?.problem == "signed_out" {
                    // A tap that waits is not to open anything of it.
                    pages.cancel()
                    if messages?.accessEnded() == true { closeSendTo() }
                    if calls?.supported == true || calls?.shown != nil { calls?.reset() }
                    // Nothing of it may wake the phone any more, also if the server still tries.
                    wake?.accessEnded()
                    callPush?.accessEnded()
                }
                tidy?.run()
                tracks?.refresh()
                plan?.refreshRoutes()
                stats?.valuesMayBeStale()
                pack?.settled()
                // Own messages that waited may have gone out.
                messages?.settled()
            }
            // A tapped notice waits while a voice note is spoken or an alert stands.
            pages.blocked = { [weak media] in media?.voiceRecording == true || SystemAlerts.showing() }
            account.onChanged = {
                [weak tracks, weak sync, weak plan, weak stats, weak pack, weak messages, weak live, weak wake,
                 weak bodyData, weak calls, weak callPush, pages, delegate] in
                // No message or call of the previous account may wake the phone; the new one registers.
                wake?.accountChanged()
                callPush?.accountChanged()
                // Nor may a tap for it open anything.
                pages.cancel()
                delegate.forgetTap()
                // No position goes out for it any more, and nobody it saw stays on the map.
                live?.reset()
                // No call of the previous account goes on, and the new one may have none.
                calls?.reset()
                // Nothing of the previous account may show on the statistics page.
                stats?.reset()
                // Nor on the packing pages; an open packing list closes.
                pack?.reset()
                // Nor on the message pages, which close.
                messages?.reset()
                closeSendTo()
                stats?.valuesMayBeStale()
                sync?.refresh()
                tracks?.accountChanged()
                plan?.accountChanged()
                // Nor on the page "Körperdaten": nothing stored or typed for it stays, no late answer shows.
                bodyData?.reset()
            }
            // Opening a tour shows it, also the same one again below a tab a link drew up.
            tracks.onOpen = { [weak guide, weak sheet] in
                guide?.following = false
                sheet?.showTour()
            }
            let trip = TripController(core: start.host.core)
            self.wake = wake
            self.callPush = callPush
            self.tidy = tidy
            self.account = account
            let callWindow = CallWindow(calls: calls, pages: pages, dark: map.$dark.eraseToAnyPublisher())
            self.callWindow = callWindow
            #if DEBUG && targetEnvironment(simulator)
            CallRemote.start(calls: calls, messages: messages)
            #endif
            phase = .ready(
                start, map, plan, regions, search, routeHere, recording, tracks, guide, media, transfer, sync,
                sheet, trip, stats, pack, messages, live, bodyData, calls)
            // Tours of older versions of the app may lack their values.
            stats.valuesMayBeStale()
            // The conversations and the count on the way in.
            messages.refresh()
            // A token that came early goes to it; then the registration is renewed, without a question.
            if let wake {
                delegate.attach(wake)
                wake.started()
            }
            // On screen already: `onChange(of: scenePhase)` only tells later changes, and the
            // change to `.active` may have come before the map screen was there to see it. The
            // `scenePhase` of this view may be that of when `start` began.
            let onScreen = UIApplication.shared.applicationState != .background
            location.mapOnScreen = onScreen
            if onScreen {
                sync.enteredForeground()
                account.finishSignOuts()
                map.setMapVisible(true)
                trip.setVisible(true)
                messages.setAppActive(true)
                live.setMapVisible(true)
                calls.setInFront(true)
                // A call may have been answered before there was a screen.
                callWindow.update()
                tidy?.run()
            }
        case .failure(let error):
            phase = .failed(describe(error))
        }
    }
}
