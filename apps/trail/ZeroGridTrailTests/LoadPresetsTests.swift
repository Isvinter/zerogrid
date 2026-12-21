import XCTest
@testable import ZeroGridTrail

final class LoadPresetsTests: XCTestCase {
    private var suite = ""
    private var defaults: UserDefaults!

    override func setUp() {
        suite = "LoadPresetsTests.\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suite)
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suite)
    }

    func testNothingIsRemembered() {
        XCTAssertNil(LoadPresets(defaults: defaults).grams(for: "hike"))
    }

    func testRemembersPerActivityAndAcrossInstances() {
        LoadPresets(defaults: defaults).remember(3_500, for: "hike")
        LoadPresets(defaults: defaults).remember(12_000, for: "bike")
        let presets = LoadPresets(defaults: defaults)
        XCTAssertEqual(presets.grams(for: "hike"), 3_500)
        XCTAssertEqual(presets.grams(for: "bike"), 12_000)
        XCTAssertNil(presets.grams(for: "ski"))
        XCTAssertNotNil(defaults.object(forKey: "energy.load.hike"))
    }

    func testNilAndZeroForgetOnlyThatActivity() {
        let presets = LoadPresets(defaults: defaults)
        presets.remember(3_500, for: "hike")
        presets.remember(12_000, for: "bike")
        presets.remember(0, for: "hike")
        XCTAssertNil(presets.grams(for: "hike"))
        XCTAssertNil(defaults.object(forKey: "energy.load.hike"))
        presets.remember(nil, for: "bike")
        XCTAssertNil(presets.grams(for: "bike"))
    }
}
