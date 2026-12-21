import CoreLocation
import Foundation

/// What a tap on the map does.
enum MapMode: String {
    /// "Wegpunkte setzen" is on: every tap sets a waypoint, and waypoints can be dragged.
    case waypoints
    /// The normal state, with the switch off: a tap chooses a leg of the route or a section
    /// of a track, and sections can be changed.
    case sections
}

/// German texts for what the core names by a code.
enum PlanTexts {
    /// Profiles in the order they are offered, as on the desktop.
    static let profileOrder = ["hike", "mtb", "trekking", "road_bike", "longboard", "car", "manual"]

    static func profile(_ profile: String) -> String {
        switch profile {
        case "hike": return "Wandern"
        case "mtb": return "MTB"
        case "trekking": return "Trekkingrad"
        case "road_bike": return "Rennrad"
        case "longboard": return "Longboard"
        case "car": return "Auto"
        case "manual": return "Skitour (manuell)"
        default: return profile
        }
    }

    static func option(_ key: String) -> String {
        switch key {
        case "use_hills": return "Steigungen (meiden ↔ egal)"
        case "use_roads": return "Straßen (meiden ↔ egal)"
        case "avoid_bad_surfaces": return "Schlechten Belag meiden"
        case "max_hiking_difficulty": return "Schwierigkeit bis (SAC)"
        default: return key
        }
    }

    /// The text for an error code of the core; `fallback` (the core's own
    /// English message) for a code without a translation.
    static func error(code: String, fallback: String) -> String {
        switch code {
        case "route_too_few_waypoints": return "Eine Route braucht Start und Ziel"
        case "route_not_found":
            return "Keine Route gefunden – für dieses Profil gibt es keinen Weg zwischen den Wegpunkten"
        case "routing_unavailable":
            return "Keine Routingdaten: Alle Wegpunkte müssen in einer installierten Region mit Routing liegen"
        case "routing_incompatible":
            return "Die Routingdaten dieser Region passen nicht zu dieser App-Version – bitte die Region neu laden"
        case "routing": return "Die Route kann nicht berechnet werden"
        case "route_plan": return "Die gespeicherte Route kann nicht gelesen werden"
        case "no_route_planned": return "Es ist keine Route geplant"
        case "storage": return "Datenbankfehler"
        default: return fallback
        }
    }

    static func error(_ error: Error) -> String {
        if case CoreError.PlanNotShown = error {
            return "Nicht gespeichert: Die Route hat sich beim Speichern geändert. Bitte noch einmal speichern"
        }
        if case CoreError.Failed(let code, let message) = error {
            return self.error(code: code, fallback: message)
        }
        return error.localizedDescription
    }
}

/// The number of the newest computation, readable from the planning queue.
private final class Newest: @unchecked Sendable {
    private let lock = NSLock()
    private var number = 0

    func next() -> Int {
        lock.lock()
        defer { lock.unlock() }
        number += 1
        return number
    }

    var current: Int {
        lock.lock()
        defer { lock.unlock() }
        return number
    }
}

/// The route being planned, as the screen sees it. It holds the request (the
/// waypoints, the legs with their profiles, the stage ends) and the answer of
/// the core. Every change of the request is made by the core (`plan…`
/// functions); this only says which change the user asked for.
@MainActor
final class PlanController: ObservableObject {
    private let core: CoreApp
    private let overlay: RouteOverlay
    /// What a sport starts with; taken when the planning takes a sport anew, never into a route that is there.
    let presets: RoutePresets

    /// The profiles of the core, in the order they are offered.
    @Published private(set) var profiles: [ProfileChoice]
    @Published private(set) var request = planEmpty() {
        didSet {
            guard request != oldValue else { return }
            // A leg that is gone, or whose place in the route may have moved, is no longer chosen.
            if let selectedLeg, selectedLeg >= request.legs.count || request.waypoints.count != oldValue.waypoints.count {
                selectLeg(nil)
            }
            onRouteChanged?()
        }
    }
    /// The answer to `request`, or to an older one while `planning`.
    @Published private(set) var plan: PlanResult?
    /// The leg the user chose on the map; the form shows and changes it.
    @Published private(set) var selectedLeg: Int?
    /// What the form shows: the profile and settings of the chosen leg, or else
    /// of the last leg and of new legs.
    @Published private(set) var profile: String
    @Published private(set) var options: [String: Double] = [:]
    /// What a tap on the map does; "Wegpunkte setzen" is off after every start of the app.
    /// Changes with the switch on the map, and goes off when a section is chosen in a list.
    @Published var mode = MapMode.sections {
        didSet {
            guard mode != oldValue else { return }
            if mode == .waypoints { selectLeg(nil) }
            applyMode()
        }
    }
    /// With "Wegpunkte setzen" on a tap on the map sets a waypoint, also on the route's own
    /// line or a track (a way back on the same path); with it off legs are chosen.
    var picking: Bool { mode == .waypoints }
    /// A computation is running.
    @Published private(set) var planning = false
    /// Why the route or a leg of it could not be computed.
    @Published var message: String?
    /// Where the finger was last on the elevation profile.
    @Published private(set) var cursor: ElevationSample?
    /// The waypoint whose menu is open.
    @Published var menuWaypoint: Int?
    /// The saved routes, newest first.
    @Published private(set) var routes: [SavedRoute] = []
    /// The saved route that "save" overwrites: the one loaded or saved last.
    @Published private(set) var loaded: SavedRoute?
    /// A short confirmation, e.g. after saving.
    @Published var notice: String?

    /// The routes the desktop offers, as read last; nil before the first reading.
    @Published private(set) var remoteRoutes: [RemoteRouteEntry]?
    /// Why the desktop's routes could not be read.
    @Published private(set) var remoteFailure: String?
    /// No address of the desktop is set yet.
    @Published private(set) var remoteNoSource = false
    /// A route is being taken over.
    @Published private(set) var remoteImporting = false
    /// What became of the route taken over last, as a text.
    @Published var remoteNotice: String?
    /// The same as the core's code; for the self-test.
    private var importOutcome: String?
    /// Counts the readings of the desktop's routes, so that a slow one cannot replace a newer one.
    private var remoteReads = 0

    /// Computations run here one after the other, off the main thread; so do
    /// the other calls that change what the core holds as the planned route.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.plan", qos: .userInitiated)
    /// A saved route is being loaded or one of the desktop taken over. Until
    /// that is done the planning is not changed: the core is about to replace
    /// the planned route and the route "save" overwrites, and a change made
    /// meanwhile would end up saved over the wrong route.
    @Published private(set) var replacing = false
    /// Counts the computations, so that a slow answer cannot replace a newer one.
    private let newest = Newest()
    /// Counts the computations asked for on the main thread; one since the
    /// loaded route was shown as saved is a change made here.
    private var planStarts = 0
    /// The route last shown as saved (loaded, saved, or followed after a
    /// round), with `planStarts` then.
    private var shownAt: (id: String, starts: Int)?
    /// The hint that the loaded route was let go, shown with the next answer
    /// of a computation; dropped when another route is shown or a new one begun.
    private var pendingHint: String?
    /// A round took the loaded route while another was being loaded or one
    /// of the desktop taken over: settled when that is done.
    private var roundWhileReplacing: (id: String, gone: Bool)?
    /// A round that took routes is being handled, from `routesSynced` until
    /// the planner followed or let go; "save" waits for it.
    @Published private(set) var handlingRound = false
    /// Routes of rounds told while one is being handled; handled next.
    private var waitingRounds: [String] = []
    /// A "save" asked for while a round was being handled, with the loaded
    /// route and `op` then: it runs after the round only if nothing but the
    /// round itself decided anew meanwhile.
    private var heldSave: (name: String, asNew: Bool, clicked: String?, op: Int)?
    /// Counts what decides anew which route the planner stands for: loading,
    /// saving, a new route, a takeover, letting a route go. An answer of the
    /// core that comes after such a step does not set the loaded route.
    private var op = 0
    /// From the user's input to the drawn route, per computed plan; for the self-test.
    private(set) var planTimes: [TimeInterval] = []
    /// Self-test: after this many computed routes every computation fails as a whole.
    var failPlansAfter: Int?
    /// A tap on the map, asked first: true if it was taken, e.g. by a search hit.
    var onMapTap: ((CLLocationCoordinate2D) -> Bool)?
    /// A tap beside every line while "Wegpunkte setzen" is off.
    var onFreeTap: (() -> Void)?
    /// The mode changed, or `applyMode` told it.
    var onModeChanged: ((MapMode) -> Void)?
    /// A tap that set a waypoint; whether it was the first of the route.
    var onPickedTap: ((CLLocationCoordinate2D, Bool) -> Void)?
    /// The waypoints or legs of the planned route changed.
    var onRouteChanged: (() -> Void)?
    /// A route was drawn: its legs as the guidance measures them (a failed
    /// one straight), and its number of waypoints. Empty without a route.
    var onRouteDrawn: ((_ legs: [[CLLocationCoordinate2D]], _ waypoints: Int) -> Void)?

    /// The sport chosen last, which "Route hierher" plans with.
    nonisolated static let lastProfileKey = "lastRouteProfile"
    /// Runs once the route being computed is there, with the number of its
    /// computation; dropped if it fails or a newer request takes its place.
    private var afterPlanned: (number: Int, action: () -> Void)?

    /// Forgets the sport chosen last; for `-resetData`, so that a test does not plan with
    /// the sport of the one before.
    nonisolated static func resetSettings(_ defaults: UserDefaults = .standard) {
        defaults.removeObject(forKey: lastProfileKey)
    }

    init(core: CoreApp, map: MapController, presets: RoutePresets) {
        self.core = core
        overlay = map.route
        self.presets = presets
        let profiles = Self.profiles(of: core)
        self.profiles = profiles
        profile = profiles.first { $0.profile == "hike" }?.available == true ? "hike" : "manual"
        takePreset()
        presets.onChanged = { [weak self] profile in self?.presetChanged(profile) }
        overlay.onTap = { [weak self] at in
            guard let self else { return }
            if self.onMapTap?(at) == true { return }
            switch self.mode {
            case .waypoints:
                let first = self.request.waypoints.isEmpty
                self.addWaypoint(at)
                self.onPickedTap?(at, first)
            case .sections:
                // Beside every line: the choice goes, and nothing else happens.
                self.selectLeg(nil)
                self.onFreeTap?()
            }
        }
        overlay.onLegTap = { [weak self] index in self?.chooseLeg(index) }
        // The menu opens whether "Wegpunkte setzen" is on or off.
        overlay.onWaypointTap = { [weak self] index in
            guard let self, self.request.waypoints.indices.contains(index) else { return }
            self.menuWaypoint = index
        }
        overlay.onWaypointMove = { [weak self] index, to in self?.moveWaypoint(index, to: to) }
        routes = (try? core.savedRoutes()) ?? []
    }

    /// Gives the mode to the overlay and to `onModeChanged`. `didSet` does not run for the
    /// value the controller starts with: the app calls this once it has wired `onModeChanged`.
    func applyMode() {
        overlay.choosesLegs = mode == .sections
        overlay.movesWaypoints = mode == .waypoints
        onModeChanged?(mode)
    }

    private static func profiles(of core: CoreApp) -> [ProfileChoice] {
        let known = core.routeProfiles()
        return PlanTexts.profileOrder.compactMap { name in known.first { $0.profile == name } }
    }

    /// The regions changed: other profiles may be computable now, and the
    /// planned route is computed again with the data that is there.
    func regionsChanged() {
        profiles = Self.profiles(of: core)
        // A route that is being loaded is computed with the new data anyway.
        if request.waypoints.count >= 2, !replacing { compute() }
    }

    // MARK: The form

    /// The settings the chosen profile offers.
    var optionSpecs: [OptionInfo] {
        profiles.first { $0.profile == profile }?.options ?? []
    }

    func value(of spec: OptionInfo) -> Double {
        options[spec.key] ?? spec.default
    }

    /// What a new leg gets: the profile and the settings that were changed.
    var newLeg: LegInput { formLeg }

    private var formLeg: LegInput {
        LegInput(
            profile: profile,
            options: optionSpecs.compactMap { spec in options[spec.key].map { OptionValue(key: spec.key, value: $0) } })
    }

    func choose(profile: String) {
        guard !replacing, profile != self.profile else { return }
        self.profile = profile
        takePreset()
        if profile != "manual", selectedLeg == nil { UserDefaults.standard.set(profile, forKey: Self.lastProfileKey) }
        formChanged()
    }

    func set(option key: String, to value: Double) {
        guard !replacing else { return }
        options[key] = value
        formChanged()
    }

    /// The form takes the preset of its profile: what differs from the core's defaults. Only
    /// when the planning takes a sport anew; a leg shown in the form keeps its own values.
    private func takePreset() {
        options = presets.options(for: profile, specs: optionSpecs)
    }

    /// A preset changed: the form follows only while nothing is planned, so that a route
    /// that is there keeps its values; also a loaded route emptied with "Rückgängig", whose
    /// last leg the form still shows.
    private func presetChanged(_ profile: String) {
        guard profile == self.profile, request.waypoints.isEmpty, loaded == nil, !replacing else { return }
        takePreset()
    }

    /// The chosen leg follows the form; without one, the last leg does.
    private func formChanged() {
        guard !request.legs.isEmpty else { return }
        if let selectedLeg {
            request = planSetLeg(request: request, index: UInt32(selectedLeg), leg: formLeg)
        } else {
            request = planSetLastLeg(request: request, leg: formLeg)
        }
        compute()
    }

    /// A leg chosen on the map: the section of a track goes.
    func chooseLeg(_ index: Int) {
        selectLeg(index)
        if selectedLeg == index { onLegChosen?() }
    }

    /// A leg was chosen on the map.
    var onLegChosen: (() -> Void)?
    /// A leg and a section were both under the finger: the user chooses.
    @Published var ambiguousTap: AmbiguousTap?

    struct AmbiguousTap: Identifiable {
        let leg: Int
        let section: SectionRef
        var id: String { "\(leg)-\(section.status)" }
    }

    /// Chooses leg `index` of the route, or none with nil. The form then shows
    /// that leg, or again the last one; nothing is computed anew.
    func selectLeg(_ index: Int?) {
        if let index {
            // A tap on the line arrives late; plan mode may have come on meanwhile.
            guard !replacing, !picking, request.legs.indices.contains(index) else { return }
        }
        guard index != selectedLeg else { return }
        selectedLeg = index
        if let leg = (index.map { request.legs[$0] } ?? request.legs.last) {
            showInForm(leg)
        }
        overlay.select(leg: index)
    }

    /// Splits the chosen leg with a point at half its computed length (in the
    /// middle of the straight line for a failed one); both halves keep its
    /// profile, and only they are computed anew.
    func splitSelectedLeg() {
        guard !replacing, !planning, let index = selectedLeg, request.legs.indices.contains(index) else { return }
        var line: [LatLon] = []
        if let plan, plan.request == request, plan.legs.indices.contains(index), plan.legs[index].errorCode == nil {
            line = plan.legs[index].line
        }
        selectLeg(nil)
        request = planSplitLeg(request: request, index: UInt32(index), line: line)
        compute()
    }

    private func showInForm(_ leg: LegInput) {
        profile = leg.profile
        options = Dictionary(leg.options.map { ($0.key, $0.value) }, uniquingKeysWith: { $1 })
    }

    // MARK: Waypoints

    var canMarkStageEnd: Bool {
        guard let index = menuWaypoint else { return false }
        return index > 0 && index < request.waypoints.count - 1
    }

    func endsStage(_ index: Int) -> Bool {
        request.stageEnds.contains(UInt32(index))
    }

    private func addWaypoint(_ at: CLLocationCoordinate2D) {
        guard !replacing else { return }
        request = planAddWaypoint(
            request: request, at: LatLon(lat: at.latitude, lon: at.longitude), leg: formLeg)
        compute()
    }

    private func moveWaypoint(_ index: Int, to: CLLocationCoordinate2D) {
        // The pin goes back to where the route has it.
        guard !replacing else { return drawWaypoints() }
        request = planMoveWaypoint(
            request: request, index: UInt32(index), to: LatLon(lat: to.latitude, lon: to.longitude))
        compute()
    }

    func removeWaypoint(_ index: Int) {
        guard !replacing else { return }
        let rest = planRemoveWaypoint(request: request, index: UInt32(index))
        // The last waypoint gone ("Rückgängig" to the end): no route is left, and none stays loaded, as
        // after "Leeren". Otherwise the saved route kept its mark in the list and its pack list counted
        // when a recording is saved, and "Leeren" is no longer offered without waypoints.
        if rest.waypoints.isEmpty {
            clear()
            return
        }
        request = rest
        compute()
    }

    func toggleStageEnd(_ index: Int) {
        guard !replacing else { return }
        request = planToggleStageEnd(request: request, index: UInt32(index))
        compute()
    }

    /// Takes the last waypoint away.
    func undo() {
        guard !request.waypoints.isEmpty else { return }
        removeWaypoint(request.waypoints.count - 1)
    }

    /// Starts afresh; the next "save" stores a new route.
    func clear() {
        guard !replacing else { return }
        selectLeg(nil)
        request = planEmpty()
        takePreset()
        loaded = nil
        pendingHint = nil
        op += 1
        let core = core
        queue.async { core.startNewRoute() }
        compute()
    }

    // MARK: Route to a search result

    var isReplacingRoute: Bool { replacing }

    /// A new route from `from` to `to`, in place of the one on the map.
    func startRoute(from: CLLocationCoordinate2D, to: CLLocationCoordinate2D) -> Bool {
        guard !replacing else { return false }
        // A chosen leg is not what the new route is made of.
        selectLeg(nil)
        // A loaded route counts as one before, too.
        let hadRoute = !request.waypoints.isEmpty || loaded != nil
        useRouteHereProfile()
        // The form showed the last leg of the route before.
        if hadRoute { takePreset() }
        loaded = nil
        let leg = formLeg
        let first = planAddWaypoint(request: planEmpty(), at: LatLon(lat: from.latitude, lon: from.longitude), leg: leg)
        request = planAddWaypoint(request: first, at: LatLon(lat: to.latitude, lon: to.longitude), leg: leg)
        pendingHint = nil
        op += 1
        let core = core
        queue.async { core.startNewRoute() }
        compute()
        return true
    }

    /// A new route that begins at `at`, in place of the one on the map.
    func beginRoute(at: CLLocationCoordinate2D) -> Bool {
        guard !replacing else { return false }
        // A chosen leg is not what the new route is made of.
        selectLeg(nil)
        // A loaded route counts as one before, too.
        let hadRoute = !request.waypoints.isEmpty || loaded != nil
        useRouteHereProfile()
        // The form showed the last leg of the route before.
        if hadRoute { takePreset() }
        loaded = nil
        request = planAddWaypoint(request: planEmpty(), at: LatLon(lat: at.latitude, lon: at.longitude), leg: formLeg)
        pendingHint = nil
        op += 1
        let core = core
        queue.async { core.startNewRoute() }
        compute()
        return true
    }

    /// Off the route during the guidance: the route goes on from `from` to
    /// waypoint `index` and on as before; the part before is dropped without
    /// asking. The new leg is routed like the core's way back: with the leg it
    /// replaces, else the last routed one before, else the first after; never
    /// straight. The route no longer stands for a saved one: "save" stores a new route.
    func reroute(from: LatLon, toWaypoint index: Int) {
        let old = request
        guard !replacing, old.waypoints.indices.contains(index), old.legs.count == old.waypoints.count - 1,
            !old.legs.isEmpty
        else { return }
        let count = old.waypoints.count - index + 1
        var new = old
        new.waypoints = [from] + Array(old.waypoints[index...])
        new.legs = [Self.rerouteLeg(old.legs, replacing: max(index - 1, 0))] + Array(old.legs[index...])
        new.stageEnds = old.stageEnds
            .map { Int($0) - index + 1 }
            .filter { $0 > 0 && $0 < count - 1 }
            .map { UInt32($0) }
        loaded = nil
        op += 1
        request = new
        let core = core
        queue.async { core.detachPlannedRoute() }
        compute()
    }

    /// The leg for the way from the position: as `way_back_spec` in the core.
    static func rerouteLeg(_ legs: [LegInput], replacing index: Int) -> LegInput {
        let routed = { (leg: LegInput) in leg.profile != "manual" }
        if routed(legs[index]) { return legs[index] }
        return legs[..<index].last(where: routed) ?? legs[(index + 1)...].first(where: routed) ?? legs[index]
    }

    /// `to` becomes the next destination of the route on the map.
    func appendTarget(_ to: CLLocationCoordinate2D) -> Bool {
        guard !replacing else { return false }
        // The new leg is made like the last one, and a chosen leg keeps its values.
        selectLeg(nil)
        useRouteHereProfile()
        request = planAddWaypoint(request: request, at: LatLon(lat: to.latitude, lon: to.longitude), leg: formLeg)
        compute()
        return true
    }

    /// The form shows the last profile, with its preset if that is a change. The open route stays as it is.
    private func useRouteHereProfile() {
        let available = { [profiles] (name: String?) -> Bool in
            name != nil && name != "manual" && profiles.contains { $0.profile == name && $0.available }
        }
        let last = UserDefaults.standard.string(forKey: Self.lastProfileKey)
        guard let chosen = available(last) ? last : available("hike") ? "hike" : nil, chosen != profile else { return }
        profile = chosen
        takePreset()
    }

    /// The first leg that failed in a way a straight line can stand in for.
    var straightLineLeg: Int? {
        guard !planning else { return nil }
        return plan?.legs.firstIndex { leg in leg.errorCode.map { legCanConnectStraight(code: $0) } ?? false }
    }

    func straightLineText(leg: Int) -> String {
        plan?.legs[leg].errorCode == "routing_unavailable"
            ? "Für dieses Stück gibt es keine Routing-Daten."
            : "Keine Route gefunden. Versuche ein anderes Profil, verschiebe den Punkt oder verbinde gerade."
    }

    func connectStraight(leg: Int) {
        guard !replacing, request.legs.indices.contains(leg) else { return }
        request = planSetLeg(request: request, index: UInt32(leg), leg: LegInput(profile: "manual", options: []))
        compute()
    }

    // MARK: Saved routes

    /// What a route is called if the user gives no name, as on the desktop.
    var defaultName: String {
        guard let plan else { return "" }
        return "\(profileNames(plan.legs.map(\.profile))) \(Format.distance(plan.total.distanceM))"
    }

    /// Runs `work` after the computations that are under way, and `done` with
    /// its result and the saved routes on the main thread.
    private func store<T: Sendable>(
        _ work: @escaping @Sendable (CoreApp) throws -> T, done: @escaping @MainActor (T) -> Void,
        failed: @escaping @MainActor () -> Void = {}
    ) {
        let core = core
        let op = op
        queue.async { [weak self] in
            let result = Result { try work(core) }
            // Also after a failure: what failed may have changed the loaded route.
            let routes = try? core.savedRoutes()
            let loadedId = core.loadedRouteId()
            DispatchQueue.main.async {
                guard let self else { return }
                if let routes { self.routes = routes }
                // Decided anew since (a load, a save, a new route, a round let it go): that stands.
                if op == self.op { self.loaded = self.routes.first { $0.id == loadedId } }
                switch result {
                case .success(let value):
                    done(value)
                case .failure(let error):
                    failed()
                    self.message = PlanTexts.error(error)
                }
            }
        }
    }

    /// Stores the planned route: over the route loaded or saved last, or as a
    /// new one (always, with `asNew`). The core writes only what the screen
    /// shows; if it plans another route (a newer plan of another device not
    /// shown yet, or a plan asked here that it dropped), the screen is planned
    /// again, which lets such a route go in the core, and saved once more.
    func save(name: String, asNew: Bool) {
        save(name: name, asNew: asNew, clicked: loaded?.id)
    }

    /// `clicked`: the route loaded when "save" was tapped.
    private func save(name: String, asNew: Bool, clicked: String?) {
        // The button is off then; the planner is about to show another route.
        guard !replacing else { return }
        // A round is being handled: the save follows once it is.
        guard !handlingRound else {
            heldSave = (name: name, asNew: asNew, clicked: clicked, op: op)
            return
        }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let name = trimmed.isEmpty ? defaultName : trimmed
        op += 1
        let op = op
        // What is saved: the computations asked for so far, not those after.
        let starts = planStarts
        let shown = request
        store({ core in
            let write = {
                try asNew ? core.saveRouteAsNew(name: name, shown: shown) : core.saveRoute(name: name, shown: shown)
            }
            do {
                return try write()
            } catch CoreError.PlanNotShown {
                // Once more after planning what is on screen; a second refusal is an error.
                _ = try core.planRoute(request: shown)
                return try write()
            }
        }, done: { [weak self] saved in
            guard let self, op == self.op else { return }
            self.shownAt = (id: saved.id, starts: starts)
            if !asNew, let clicked, saved.id != clicked {
                // The core had let the route go: stored anew, the other device's plan stays.
                let gone = !self.routes.contains { $0.id == clicked }
                self.message = gone ? SyncTexts.routeSavedAfterDelete : SyncTexts.routeSavedAsNew
            } else {
                self.notice = "Route gespeichert"
            }
        })
    }

    /// Shows a saved route with its waypoints and settings, ready to be changed.
    func load(_ route: SavedRoute) {
        guard !replacing else { return }
        replacing = true
        planning = true
        op += 1
        // Whatever is still being computed belongs to the route before.
        _ = newest.next()
        store({ core in try core.loadRoute(id: route.id) }, done: { [weak self] plan in
            guard let self else { return }
            self.replacing = false
            self.shownAt = self.loaded.map { (id: $0.id, starts: self.planStarts) }
            self.show(loaded: plan)
            self.onLoaded?()
        }, failed: { [weak self] in
            guard let self else { return }
            self.replacing = false
            self.settleRound()
            // Nothing was loaded: the planning on the screen stays, and its
            // route is computed again, because the answer under way was dropped.
            self.compute()
        })
    }

    /// Puts a route the core has loaded on the screen and, with `fit`, the map around it.
    private func show(loaded plan: PlanResult, fit: Bool = true) {
        planning = false
        message = nil
        pendingHint = nil
        self.plan = plan
        selectLeg(nil)
        request = plan.request
        if let last = plan.request.legs.last { showInForm(last) }
        drawWaypoints()
        drawLegs()
        // A round noted while this route was being loaded: the route shown settles it.
        if roundWhileReplacing != nil {
            roundWhileReplacing = nil
            roundHandled()
        }
        guard fit else { return }
        overlay.fit(plan.request.waypoints.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) }
            + plan.legs.flatMap { $0.line.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) } })
    }

    /// Called when a saved route was loaded, to make room for the map.
    var onLoaded: (() -> Void)?

    func rename(_ route: SavedRoute, to name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        store({ core in try core.renameRoute(id: route.id, name: name) }, done: { _ in })
    }

    func delete(_ route: SavedRoute) {
        store({ core in try core.deleteRoute(id: route.id) }, done: { _ in })
    }

    // MARK: Synchronisation

    /// Reads the saved routes again, for their signs after a round or a change
    /// of the account. The route "save" overwrites stays the one it was.
    func refreshRoutes() {
        let core = core
        queue.async { [weak self] in
            guard let routes = try? core.savedRoutes() else { return }
            DispatchQueue.main.async { [weak self] in self?.took(routes) }
        }
    }

    /// Another account, or none: a "save" that waits was meant for the account before.
    func accountChanged() {
        heldSave = nil
        refreshRoutes()
    }

    private func took(_ routes: [SavedRoute]) {
        if routes != self.routes { self.routes = routes }
        if let loaded, let fresh = routes.first(where: { $0.id == loaded.id }), fresh != loaded { self.loaded = fresh }
    }

    /// A round took these routes from the server: the list is read again. If
    /// the loaded route is among them, the planner follows the core while
    /// nothing was changed here since the route was shown as saved: it shows
    /// the new plan. Otherwise it lets the route go: the waypoints, the line
    /// and a running guidance stay, the core no longer stands for the route,
    /// so "save" stores a new one; the user is told once, also when the route
    /// was deleted elsewhere.
    ///
    /// Afterwards `loaded` is the core's loaded route and the core's planned
    /// route the one on screen, whatever the order of the round and the
    /// computations asked here.
    func routesSynced(_ ids: [String]) {
        // One round after the other: a save waits for all of them.
        guard !handlingRound else {
            waitingRounds += ids
            return
        }
        handlingRound = true
        handleRound(ids)
    }

    private func handleRound(_ ids: [String]) {
        let began = loaded?.id
        let named = began.map { ids.contains($0) } ?? false
        let core = core
        // After the computations under way: the core holds what they planned.
        // The plan itself is read only to be shown: reading it tells the core
        // that the screen has it, and a change asked for before that makes
        // the core let the route go by itself.
        queue.async { [weak self] in
            let routes = try? core.savedRoutes()
            let loadedId = core.loadedRouteId()
            DispatchQueue.main.async { [weak self] in
                self?.synced(began: named ? began : nil, routes: routes, loadedId: loadedId)
            }
        }
    }

    /// A round is handled: the next one, else a "save" that waited for it.
    /// If the round let the route go, it stores a new route and says so.
    /// Not if the user made the planner stand for another route meanwhile
    /// (one loaded or taken over, a new one begun): it is dropped.
    private func roundHandled() {
        guard waitingRounds.isEmpty else {
            let ids = waitingRounds
            waitingRounds = []
            return handleRound(ids)
        }
        handlingRound = false
        guard let held = heldSave else { return }
        heldSave = nil
        if held.op == op { save(name: held.name, asNew: held.asNew, clicked: held.clicked) }
    }

    /// `id`: the loaded route if the round took it. `routes` is nil if the list could not be read.
    private func synced(began id: String?, routes: [SavedRoute]?, loadedId: String?) {
        if let routes { took(routes) }
        // The planner moved on meanwhile (another route, a new one): that decides.
        guard let id, loaded?.id == id else { return roundHandled() }
        let gone = routes.map { list in !list.contains { $0.id == id } } ?? false
        // Settled when the load or takeover is done.
        guard !replacing else {
            roundWhileReplacing = (id: id, gone: gone)
            return
        }
        // A computation asked for since the route was shown as saved, perhaps
        // before the core took the new plan in, perhaps after: a change.
        let edited = shownAt?.id != id || shownAt?.starts != planStarts
        guard !edited, !gone, loadedId == id else {
            // Still loaded in the core: it followed, and the change here is still on its way.
            letGo(id, gone: gone, replan: loadedId == id)
            return roundHandled()
        }
        let starts = planStarts
        let core = core
        queue.async { [weak self] in
            let planned = core.loadedRouteId() == id ? core.plannedRoute() : nil
            DispatchQueue.main.async { [weak self] in self?.follow(id, planned: planned, starts: starts) }
        }
    }

    /// Shows the plan the core followed, unless the planner was changed since it was read.
    private func follow(_ id: String, planned: PlanResult?, starts: Int) {
        guard loaded?.id == id else { return roundHandled() }
        guard !replacing else {
            // The plan was read: the core no longer waits for the screen to change it.
            roundWhileReplacing = (id: id, gone: false)
            return
        }
        guard let planned, planStarts == starts else {
            // Without a plan the core let the route go itself (its plan is the
            // screen's); with one, a change here came after the reading.
            letGo(id, gone: false, replan: planned != nil)
            return roundHandled()
        }
        shownAt = (id: id, starts: planStarts)
        show(loaded: planned, fit: false)
        roundHandled()
    }

    /// A load or takeover that began while a round took the loaded route is
    /// done. If it did not show a route of its own, the screen still shows
    /// the plan before the round: the route is let go.
    private func settleRound() {
        guard let round = roundWhileReplacing else { return }
        roundWhileReplacing = nil
        guard loaded?.id == round.id else { return roundHandled() }
        let core = core
        queue.async { [weak self] in
            // Planned again only if the core still holds the route (never under the guidance).
            let held = core.loadedRouteId() == round.id
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                guard self.loaded?.id == round.id else { return self.roundHandled() }
                // Another load began meanwhile: it settles this when it is done.
                guard !self.replacing else { return self.roundWhileReplacing = round }
                self.letGo(round.id, gone: round.gone, replan: held)
                self.roundHandled()
            }
        }
    }

    /// The screen stays as it is and no longer stands for route `id`.
    /// `replan`: the core may hold its followed plan; what is on screen is
    /// planned again (never when the core had let go: under the guidance
    /// that would build the guide anew).
    private func letGo(_ id: String, gone: Bool, replan: Bool) {
        loaded = nil
        // The round's own step: a "save" that waits for the round still stands.
        if heldSave?.op == op { heldSave?.op = op + 1 }
        op += 1
        let core = core
        // Only the route this began with: a "save" before this ran made a new one, which stays loaded.
        queue.async {
            if core.loadedRouteId() == id { core.detachPlannedRoute() }
        }
        if replan { compute() }
        let hint = gone ? SyncTexts.routeDeletedElsewhere : SyncTexts.routeChangedElsewhere
        // An answer still on its way would take the hint away: it comes with that answer.
        if planning {
            pendingHint = hint
        } else {
            message = hint
        }
    }

    // MARK: Routes of the desktop

    /// Reads the routes the desktop offers, off the main thread.
    func readRemoteRoutes() {
        Task { await loadRemoteRoutes() }
    }

    func loadRemoteRoutes() async {
        remoteReads += 1
        let number = remoteReads
        let core = core
        let result = await Task.detached(priority: .userInitiated) { Result { try core.remoteRoutes() } }.value
        guard number == remoteReads else { return }
        remoteNoSource = false
        remoteFailure = nil
        switch result {
        case .success(let routes):
            remoteRoutes = routes
        case .failure(CoreError.Failed("no_catalog", _)):
            remoteRoutes = nil
            remoteNoSource = true
        case .failure(let error):
            remoteRoutes = nil
            remoteFailure = describe(error)
        }
    }

    /// Takes a route of the desktop over. The core decides what that means
    /// (add, replace, restore or copy; a copy also if the loaded route was
    /// planned on and not saved). If it replaced the route that is loaded
    /// here, the core hands the desktop's version back and the screen shows
    /// it, so that "save" cannot write the old planning over it.
    func importRemote(_ route: RemoteRouteEntry) {
        guard !remoteImporting, !replacing else { return }
        remoteImporting = true
        replacing = true
        op += 1
        remoteNotice = nil
        let core = core
        // After the computations under way: the core compares the planned
        // route with the saved one to tell whether it was changed here.
        queue.async { [weak self] in
            let result = Result { (try core.importRoute(id: route.id), try core.savedRoutes(), core.loadedRouteId()) }
            DispatchQueue.main.async {
                guard let self else { return }
                self.remoteImporting = false
                self.replacing = false
                switch result {
                case .success(let (imported, routes, loadedId)):
                    self.routes = routes
                    self.loaded = routes.first { $0.id == loadedId }
                    if let plan = imported.reloaded {
                        // An answer still on its way belongs to the version before.
                        _ = self.newest.next()
                        self.shownAt = self.loaded.map { (id: $0.id, starts: self.planStarts) }
                        self.show(loaded: plan)
                    }
                    self.settleRound()
                    self.importOutcome = imported.outcome
                    let name = routes.first { $0.id == imported.id }?.name ?? route.name
                    self.remoteNotice = RemoteRouteTexts.outcome(imported.outcome, name: name)
                    self.readRemoteRoutes()
                case .failure(let error):
                    self.settleRound()
                    self.remoteNotice = RegionTexts.error(error)
                }
            }
        }
    }

    // MARK: Computing

    /// Asks the core for the route through the waypoints and shows it.
    private func compute() {
        planStarts += 1
        let number = newest.next()
        let started = Date()
        drawWaypoints()
        let core = core
        guard request.waypoints.count >= 2 else {
            plan = nil
            planning = false
            message = pendingHint
            pendingHint = nil
            drawLegs()
            queue.async { core.clearPlannedRoute() }
            return
        }
        planning = true
        let request = request
        let newest = newest
        let fail = failPlansAfter.map { planTimes.count >= $0 } ?? false
        queue.async { [weak self] in
            // The user went on meanwhile: only the newest request is worth computing.
            guard newest.current == number else { return }
            let result = Result {
                if fail { throw CoreError.Failed(code: "routing", message: "self-test: planning fails") }
                return try core.planRoute(request: request)
            }
            DispatchQueue.main.async {
                guard let self, newest.current == number else { return }
                self.computed(result, started: started)
            }
        }
    }

    /// `action` runs once the route being computed is on the map, not if it fails.
    func whenPlanned(_ action: @escaping () -> Void) {
        afterPlanned = (newest.current, action)
    }

    private func computed(_ result: Result<PlanResult, Error>, started: Date) {
        planning = false
        var after = afterPlanned.flatMap { $0.number == newest.current ? $0.action : nil }
        afterPlanned = nil
        switch result {
        case .success(let plan):
            self.plan = plan
            if let failed = plan.legs.firstIndex(where: { $0.errorCode != nil }) {
                let leg = plan.legs[failed]
                let reason = PlanTexts.error(code: leg.errorCode ?? "", fallback: leg.errorMessage ?? "")
                message = "Teilstück \(failed + 1): \(reason)"
            } else {
                message = nil
            }
        case .failure(let error):
            plan = nil
            message = PlanTexts.error(error)
            after = nil
            // Without a plan the summary of the chosen leg cannot show, and an
            // unseen choice would take the next profile away from the last leg.
            selectLeg(nil)
        }
        if let hint = pendingHint {
            // The hint first, then what went wrong with this answer.
            message = [hint, message].compactMap { $0 }.joined(separator: " ")
            pendingHint = nil
        }
        drawLegs()
        planTimes.append(Date().timeIntervalSince(started))
        after?()
    }

    // MARK: Drawing

    /// Marks a place of the elevation profile on the map.
    func showCursor(_ sample: ElevationSample?) {
        cursor = sample
        overlay.showCursor(sample.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) })
    }

    private func drawWaypoints() {
        overlay.setWaypoints(
            request.waypoints.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) },
            stageEnds: Set(request.stageEnds.map(Int.init)))
    }

    /// A failed leg is a straight line between its waypoints, in the colour for failures.
    private func drawLegs() {
        // The cursor belonged to the route before.
        showCursor(nil)
        guard let plan else {
            onRouteDrawn?([], 0)
            return overlay.show([])
        }
        let drawn = RouteOverlay.Leg.all(of: plan)
        overlay.select(leg: selectedLeg)
        overlay.show(drawn)
        onRouteDrawn?(drawn.map(\.line), plan.request.waypoints.count)
    }

    // MARK: Self-test

    /// What the UI tests read about the planning, as `key=value` pairs.
    var status: [String] {
        let list = { (values: [String]) in values.isEmpty ? "-" : values.joined(separator: ",") }
        let drawn = overlay.drawn
        var parts = [
            "waypoints=\(request.waypoints.count)",
            "legs=\(request.legs.count)",
            "leg_profiles=\(list(request.legs.map(\.profile)))",
            "stage_ends=\(list(request.stageEnds.map(String.init)))",
            "planning=\(planning ? 1 : 0)",
            "picking=\(picking ? 1 : 0)",
            "failed_legs=\(plan?.total.failedLegs ?? 0)",
            String(format: "distance_m=%.0f", plan?.total.distanceM ?? 0),
            "route_colors=\(list(drawn.colors))",
            "dashed=\(drawn.dashed)",
            "selected_leg=\(selectedLeg.map(String.init) ?? "-")",
        ]
        parts += ["routes=\(routes.count)", "route_id=\(loaded?.id ?? "-")", "route_rev=\(loaded?.rev ?? 0)"]
        if let remoteRoutes {
            parts.append("remote_routes=\(remoteRoutes.count)")
            parts.append("remote_states=\(list(remoteRoutes.map(\.state)))")
        }
        if let importOutcome { parts.append("import_outcome=\(importOutcome)") }
        if let cursor {
            parts.append(String(format: "cursor=%.5f,%.5f", cursor.lat, cursor.lon))
        }
        if !planTimes.isEmpty {
            let recent = planTimes.suffix(10).sorted()
            parts.append(String(format: "plan_ms=%.0f", recent[recent.count / 2] * 1000))
            parts.append("plans=\(planTimes.count)")
        }
        return parts
    }
}
