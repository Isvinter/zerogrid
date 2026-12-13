import XCTest
@testable import ZeroGridTrail

final class HeldFingerTests: XCTestCase {
    func testATakenPressIsNoTap() {
        var finger = HeldFinger()
        XCTAssertTrue(finger.liftIsTap)
        finger.held(taken: true)
        XCTAssertFalse(finger.liftIsTap)
        finger.down()
        XCTAssertTrue(finger.liftIsTap, "the next finger taps again")
    }

    /// With the search in use or a route being replaced: the tap still does what it does.
    func testARefusedPressStaysATap() {
        var finger = HeldFinger()
        finger.down()
        finger.held(taken: false)
        XCTAssertTrue(finger.liftIsTap)
    }
}
