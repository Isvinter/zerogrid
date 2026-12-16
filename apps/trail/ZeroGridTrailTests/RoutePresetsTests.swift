import CoreLocation
import XCTest
@testable import ZeroGridTrail

/// The presets of the choice of ways per sport: what is stored, what a leg differs in, and
/// that a changed preset leaves a route alone.
@MainActor
final class RoutePresetsTests: XCTestCase {
    private let suite = "RoutePresetsTests"
    private var defaults: UserDefaults!

    /// As the core describes "Wandern".
    private let difficulty = OptionInfo(key: "max_hiking_difficulty", min: 1, max: 6, step: 1, default: 3)
    private let hills = OptionInfo(key: "use_hills", min: 0, max: 1, step: 0.1, default: 0.8)
    private var hike: [OptionInfo] { [difficulty, hills] }

    override func setUp() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        defaults = UserDefaults(suiteName: suite)!
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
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

    private func planner(_ sandbox: Sandbox, _ presets: RoutePresets) -> PlanController {
        let location = LocationService(core: sandbox.host.core, manager: FakeLocationManager())
        let map = MapController(
            core: sandbox.host.core, location: location, bounds: nil, heading: FakeHeading(degrees: 0))
        return PlanController(core: sandbox.host.core, map: map, presets: presets)
    }

    /// A new choice of the sport takes the preset; a changed preset reaches the form while
    /// there are no waypoints, and never a route that is there.
    func testAChangedPresetLeavesTheOpenRouteAlone() throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let presets = RoutePresets(defaults: defaults)
        let roads = OptionInfo(key: "use_roads", min: 0, max: 1, step: 0.1, default: 0.1)
        presets.set(0.4, for: roads, profile: "mtb")
        let plan = planner(sandbox, presets)

        plan.choose(profile: "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.4])

        let mtbHills = try XCTUnwrap(plan.optionSpecs.first { $0.key == "use_hills" })
        presets.set(0.3, for: mtbHills, profile: "mtb")
        XCTAssertEqual(plan.options, ["use_roads": 0.4, "use_hills": 0.3], "no waypoints yet: the form follows")

        let a = CLLocationCoordinate2D(latitude: 47.575, longitude: 11.545)
        let b = CLLocationCoordinate2D(latitude: 47.578, longitude: 11.552)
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
}
