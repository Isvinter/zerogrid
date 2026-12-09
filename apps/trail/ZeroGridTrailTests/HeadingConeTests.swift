import XCTest
@testable import ZeroGridTrail

final class HeadingConeTests: XCTestCase {
    func testDegreesPrefersTrueNorth() {
        XCTAssertEqual(HeadingCone.degrees(trueHeading: 90, magneticHeading: 88, accuracy: 10), 90)
        XCTAssertEqual(HeadingCone.degrees(trueHeading: -1, magneticHeading: 88, accuracy: 10), 88)
    }

    func testNoDegreesWithoutReliableCompass() {
        XCTAssertNil(HeadingCone.degrees(trueHeading: 90, magneticHeading: 88, accuracy: -1))
        XCTAssertNil(HeadingCone.degrees(trueHeading: 90, magneticHeading: 88, accuracy: 31))
    }

    func testRotationAgainstTheMap() {
        XCTAssertEqual(HeadingCone.rotation(heading: 10, mapDirection: 350), 20, accuracy: 1e-9)
        XCTAssertEqual(HeadingCone.rotation(heading: 350, mapDirection: 10), 340, accuracy: 1e-9)
        XCTAssertEqual(HeadingCone.rotation(heading: 90, mapDirection: 0), 90, accuracy: 1e-9)
    }

    func testWantedOnlyWithVisibleMapAndDot() {
        XCTAssertTrue(HeadingCone.wanted(mapVisible: true, locating: true))
        XCTAssertFalse(HeadingCone.wanted(mapVisible: true, locating: false))
        XCTAssertFalse(HeadingCone.wanted(mapVisible: false, locating: true))
        XCTAssertFalse(HeadingCone.wanted(mapVisible: false, locating: false))
    }
}
