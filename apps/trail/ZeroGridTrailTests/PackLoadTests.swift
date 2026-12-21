import XCTest
@testable import ZeroGridTrail

/// The packing list's weight in the question after a recording.
final class PackLoadTests: XCTestCase {
    private func info(total: UInt32, packG: UInt64, missing: [String] = []) -> PackListInfo {
        PackListInfo(
            routeId: "r1", routeName: "Herzogstand", exists: false, hasModules: true, length: "day",
            sports: [], modules: [], groups: [], removed: [],
            weight: PackWeight(totalG: packG, packG: packG, missing: missing, gearCount: total),
            packed: 0, total: total)
    }

    func testAListWithoutItemsGivesNothing() {
        XCTAssertNil(PackLoad.from(info(total: 0, packG: 0)))
    }

    func testTitleAndWeight() throws {
        let load = try XCTUnwrap(PackLoad.from(info(total: 5, packG: 26_300)))
        XCTAssertEqual(load.title, "Packliste „Herzogstand“")
        XCTAssertEqual(load.weightText, "26,3 kg")
        XCTAssertNil(load.missingText)
    }

    /// Nothing weighed: the row stays and tells why nothing is added.
    func testAllWithoutWeightShowsZeroAndTheHint() throws {
        let load = try XCTUnwrap(PackLoad.from(info(total: 2, packG: 0, missing: ["Zelt", "Kocher"])))
        XCTAssertEqual(load.weightText, "0 kg")
        XCTAssertEqual(load.missingText, "ohne: Zelt, Kocher")
    }

    func testTotalAddsTheTypedPart() throws {
        let load = try XCTUnwrap(PackLoad.from(info(total: 5, packG: 26_300)))
        XCTAssertEqual(load.totalGrams(typed: 14_800, counted: true), 41_100)
        XCTAssertEqual(load.totalGrams(typed: nil, counted: true), 26_300)
        XCTAssertEqual(load.totalGrams(typed: 14_800, counted: false), 14_800)
    }

    func testTotalText() throws {
        let load = try XCTUnwrap(PackLoad.from(info(total: 5, packG: 26_300)))
        XCTAssertEqual(load.totalText(typed: "14,8", counted: true), "41,1 kg")
        XCTAssertEqual(load.totalText(typed: "", counted: false), "0 kg")
        XCTAssertEqual(load.totalText(typed: "abc", counted: true), "–")
    }
}
