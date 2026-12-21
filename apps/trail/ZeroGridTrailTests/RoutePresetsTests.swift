import CoreLocation
import XCTest
@testable import ZeroGridTrail

/// The presets of the choice of ways per sport: what is stored, what a leg differs in, and
/// that a changed preset leaves a route alone.
@MainActor
final class RoutePresetsTests: XCTestCase {
    private let suite = "RoutePresetsTests"
    private var defaults: UserDefaults!
    /// The last sport of the host app, which `choose(profile:)` writes: given back afterwards.
    private var lastProfile: Any?

    /// As the core describes "Wandern".
    private let difficulty = OptionInfo(key: "max_hiking_difficulty", min: 1, max: 6, step: 1, default: 3)
    private let hills = OptionInfo(key: "use_hills", min: 0, max: 1, step: 0.1, default: 0.8)
    private var hike: [OptionInfo] { [difficulty, hills] }

    override func setUp() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        defaults = UserDefaults(suiteName: suite)!
        lastProfile = UserDefaults.standard.object(forKey: PlanController.lastProfileKey)
        UserDefaults.standard.removeObject(forKey: PlanController.lastProfileKey)
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        if let lastProfile {
            UserDefaults.standard.set(lastProfile, forKey: PlanController.lastProfileKey)
        } else {
            UserDefaults.standard.removeObject(forKey: PlanController.lastProfileKey)
        }
    }

    func testDefaultIsNotStored() {
        let presets = RoutePresets(defaults: defaults)

        presets.set(0.8, for: hills, profile: "hike")
        XCTAssertNil(presets.values["hike"])
        XCTAssertTrue(presets.options(for: "hike", specs: hike).isEmpty)

        presets.set(0.2, for: hills, profile: "hike")
        presets.set(0.8, for: hills, profile: "hike")
        XCTAssertNil(presets.values["hike"], "back at the default the entry goes")
        XCTAssertEqual(RoutePresets(defaults: defaults).values, [:])
    }

    func testValuesSurviveARestart() {
        let presets = RoutePresets(defaults: defaults)
        presets.set(0.2, for: hills, profile: "hike")
        presets.set(5, for: difficulty, profile: "hike")

        let again = RoutePresets(defaults: defaults)

        XCTAssertEqual(again.options(for: "hike", specs: hike), ["use_hills": 0.2, "max_hiking_difficulty": 5])
    }

    func testUnknownKeysAndWildValuesAreTamed() {
        defaults.set(["hike": ["use_hills": 7, "foo": 1]], forKey: RoutePresets.storageKey)

        let presets = RoutePresets(defaults: defaults)

        XCTAssertEqual(presets.options(for: "hike", specs: hike), ["use_hills": 1])
    }

    func testGarbageInTheDefaultsIsIgnored() {
        defaults.set("abc", forKey: RoutePresets.storageKey)
        XCTAssertEqual(RoutePresets(defaults: defaults).values, [:])

        defaults.set(["hike": "x", "mtb": ["use_hills": "y", "use_roads": 0.5]], forKey: RoutePresets.storageKey)
        XCTAssertEqual(RoutePresets(defaults: defaults).values, ["mtb": ["use_roads": 0.5]])
    }

    func testReset() {
        let presets = RoutePresets(defaults: defaults)
        var heard: [String] = []
        presets.onChanged = { heard.append($0) }
        presets.set(0.2, for: hills, profile: "hike")
        presets.set(0.3, for: hills, profile: "mtb")

        presets.reset("hike")

        XCTAssertNil(presets.values["hike"])
        XCTAssertEqual(presets.values["mtb"], ["use_hills": 0.3])
        XCTAssertEqual(RoutePresets(defaults: defaults).values, ["mtb": ["use_hills": 0.3]])
        XCTAssertEqual(heard, ["hike", "mtb", "hike"])
    }

    func testSummary() {
        XCTAssertEqual(RoutePresets.summary([]), "Standard")
        XCTAssertEqual(RoutePresets.summary(["MTB", "Wandern"]), "Angepasst: MTB, Wandern")
    }

    /// Review focus 1: a loaded leg without values is computed with the core's defaults, not
    /// with the preset; so it differs from a preset that is not the default.
    func testALegWithoutValuesDiffersFromAPreset() {
        XCTAssertTrue(RoutePresets.differs([:], preset: ["use_hills": 0.2], specs: hike))
    }

    func testALegWithThePresetDoesNotDiffer() {
        XCTAssertFalse(RoutePresets.differs(["use_hills": 0.2], preset: ["use_hills": 0.2], specs: hike))
        // A value at the default stands for the same as a missing one.
        XCTAssertFalse(RoutePresets.differs(["max_hiking_difficulty": 3], preset: [:], specs: hike))
        XCTAssertFalse(RoutePresets.differs([:], preset: [:], specs: hike))
    }

    // MARK: The planner

    private let a = CLLocationCoordinate2D(latitude: 47.575, longitude: 11.545)
    private let b = CLLocationCoordinate2D(latitude: 47.578, longitude: 11.552)
    private let c = CLLocationCoordinate2D(latitude: 47.581, longitude: 11.558)
    private let d = CLLocationCoordinate2D(latitude: 47.584, longitude: 11.563)
    /// As the core describes "MTB".
    private let roads = OptionInfo(key: "use_roads", min: 0, max: 1, step: 0.1, default: 0.1)
    private let trekkingRoads = OptionInfo(key: "use_roads", min: 0, max: 1, step: 0.1, default: 0.3)

    private func planner(_ sandbox: Sandbox, _ presets: RoutePresets) -> PlanController {
        plannerOnMap(sandbox, presets).plan
    }

    private func plannerOnMap(_ sandbox: Sandbox, _ presets: RoutePresets) -> (plan: PlanController, map: MapController) {
        let location = LocationService(core: sandbox.host.core, manager: FakeLocationManager())
        let map = MapController(
            core: sandbox.host.core, location: location, bounds: nil, heading: FakeHeading(degrees: 0))
        return (PlanController(core: sandbox.host.core, map: map, presets: presets), map)
    }

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<600 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    private func values(_ leg: LegInput?) -> [String: Double] {
        Dictionary((leg?.options ?? []).map { ($0.key, $0.value) }, uniquingKeysWith: { $1 })
    }

    /// Taps with "Wegpunkte setzen" on, as the user sets waypoints.
    private func tap(_ map: MapController, _ points: CLLocationCoordinate2D...) {
        for point in points { map.route.onTap?(point) }
    }

    /// A route of MTB with "use_roads" at 0.9 (the preset says 0.4), saved, so that it is the
    /// loaded route, and then taken back with "Rückgängig" point by point: as after "Leeren",
    /// no route stays loaded and the form takes the preset.
    private func emptiedLoadedRoute(
        _ sandbox: Sandbox, _ plan: PlanController, _ map: MapController, _ presets: RoutePresets
    ) async {
        presets.set(0.4, for: roads, profile: "mtb")
        plan.choose(profile: "mtb")
        plan.set(option: "use_roads", to: 0.9)
        plan.mode = .waypoints
        tap(map, a, b)
        XCTAssertEqual(plan.request.legs.count, 1)
        plan.save(name: "Probe", asNew: true)
        await wait("the route is saved and loaded") { plan.loaded != nil }
        plan.undo()
        plan.undo()
        XCTAssertTrue(plan.request.waypoints.isEmpty)
        XCTAssertNil(plan.loaded, "no route stays loaded (its mark in the list, its pack list)")
        // The core forgets it on the planner's queue: the pack list of the save question asks it.
        await wait("nor in the core") { sandbox.host.core.loadedRouteId() == nil }
        XCTAssertEqual(plan.options, ["use_roads": 0.4], "the form takes the preset, as after \"Leeren\"")
    }

    /// Two legs: MTB with "use_roads" at 0.9, then Trekking with its preset; the first chosen.
    private func routeWithFirstLegChosen(_ plan: PlanController, _ map: MapController, _ presets: RoutePresets) {
        presets.set(0.5, for: trekkingRoads, profile: "trekking")
        plan.choose(profile: "mtb")
        plan.set(option: "use_roads", to: 0.9)
        plan.mode = .waypoints
        tap(map, a, b, c)
        plan.choose(profile: "trekking")
        plan.mode = .sections
        plan.selectLeg(0)
        XCTAssertEqual(plan.selectedLeg, 0)
        XCTAssertEqual(plan.profile, "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.9])
        XCTAssertEqual(plan.request.legs.map(\.profile), ["mtb", "trekking"])
    }

    /// A new choice of the sport takes the preset; a changed preset reaches the form while
    /// there are no waypoints, and never a route that is there.
    func testAChangedPresetLeavesTheOpenRouteAlone() throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        presets.set(0.4, for: roads, profile: "mtb")
        let plan = planner(sandbox, presets)

        plan.choose(profile: "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.4])

        let mtbHills = try XCTUnwrap(plan.optionSpecs.first { $0.key == "use_hills" })
        presets.set(0.3, for: mtbHills, profile: "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.4, "use_hills": 0.3], "no waypoints yet: the form follows")

        XCTAssertTrue(plan.startRoute(from: a, to: b))
        let legs = plan.request.legs
        XCTAssertEqual(legs.count, 1)
        XCTAssertEqual(
            Dictionary(uniqueKeysWithValues: legs[0].options.map { ($0.key, $0.value) }),
            ["use_roads": 0.4, "use_hills": 0.3])

        presets.reset("mtb")

        XCTAssertEqual(plan.options, ["use_roads": 0.4, "use_hills": 0.3])
        XCTAssertEqual(plan.request.legs, legs)
    }

    /// `-resetData` forgets the last sport, so that one test does not plan with the sport of another.
    func testResetSettingsForgetsTheLastSport() {
        UserDefaults.standard.set("mtb", forKey: PlanController.lastProfileKey)

        PlanController.resetSettings()

        XCTAssertNil(UserDefaults.standard.object(forKey: PlanController.lastProfileKey))
    }

    /// A loaded route emptied with "Rückgängig" is gone: a changed preset reaches the form, and
    /// "Route hierher" takes the preset, not the values of its old leg.
    func testAnEmptiedLoadedRouteTakesThePresetForARouteHere() async throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        let (plan, map) = plannerOnMap(sandbox, presets)
        await emptiedLoadedRoute(sandbox, plan, map, presets)

        presets.set(0.3, for: roads, profile: "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.3], "no route: the form follows the preset")

        XCTAssertTrue(plan.startRoute(from: a, to: b))
        XCTAssertEqual(plan.request.legs.count, 1)
        XCTAssertEqual(plan.request.legs.first?.profile, "mtb")
        XCTAssertEqual(values(plan.request.legs.first), ["use_roads": 0.3])
    }

    /// The same for "Hier starten" and "Neue Route ab hier".
    func testAnEmptiedLoadedRouteTakesThePresetForABegunRoute() async throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        let (plan, map) = plannerOnMap(sandbox, presets)
        await emptiedLoadedRoute(sandbox, plan, map, presets)

        XCTAssertTrue(plan.beginRoute(at: a))
        XCTAssertEqual(plan.options, ["use_roads": 0.4])
        tap(map, b)
        XCTAssertEqual(values(plan.request.legs.first), ["use_roads": 0.4])
    }

    /// "Route hierher" over a route with a chosen leg: the new route goes on with the sport of
    /// the last leg and its preset, not with the chosen leg, which is no longer chosen.
    func testARouteHereDropsTheChosenLeg() throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        let (plan, map) = plannerOnMap(sandbox, presets)
        routeWithFirstLegChosen(plan, map, presets)

        XCTAssertTrue(plan.startRoute(from: a, to: d))

        XCTAssertNil(plan.selectedLeg)
        XCTAssertEqual(plan.request.legs.map(\.profile), ["trekking"])
        XCTAssertEqual(values(plan.request.legs.first), ["use_roads": 0.5])
    }

    /// A destination added to a route with a chosen leg: the new leg is made like the last one,
    /// not with the values of the chosen leg, which is no longer chosen.
    func testAnAddedTargetDropsTheChosenLeg() throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        let (plan, map) = plannerOnMap(sandbox, presets)
        routeWithFirstLegChosen(plan, map, presets)

        XCTAssertTrue(plan.appendTarget(d))

        XCTAssertNil(plan.selectedLeg)
        XCTAssertEqual(plan.request.legs.map(\.profile), ["mtb", "trekking", "trekking"])
        XCTAssertEqual(values(plan.request.legs[0]), ["use_roads": 0.9], "the chosen leg keeps its values")
        XCTAssertEqual(values(plan.request.legs[2]), ["use_roads": 0.5])
    }
}
