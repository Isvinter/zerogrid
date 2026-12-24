import XCTest
@testable import ZeroGridTrail

/// The stand-ins of `-callFakes`, `-callFakeIncoming` and `-messageFakes`, as the UI tests rely on them.
@MainActor
final class CallFakesTests: XCTestCase {
    private func wait(
        _ what: String, seconds: Double = 5, line: UInt = #line, until condition: () -> Bool
    ) async {
        let end = Date().addingTimeInterval(seconds)
        while !condition() && Date() < end { try? await Task.sleep(nanoseconds: 20_000_000) }
        XCTAssertTrue(condition(), what, line: line)
    }

    func testACallRingsAndIsAnswered() async {
        let calls = CallController.fake()
        calls.setInFront(true)
        await wait("supported") { calls.supported }
        calls.call(peer: "kim", name: "Kim")
        XCTAssertEqual(calls.shown?.phase, .calling)
        XCTAssertTrue(calls.pageOpen)
        XCTAssertFalse(calls.minimized)
        await wait("rings") { calls.shown?.phase == .ringing }
        await wait("talks") { calls.shown?.phase == .talking }
        XCTAssertNotNil(calls.shown?.talkingSince)

        calls.pageOpen = false
        XCTAssertTrue(calls.minimized, "the bar leads back")
        calls.hangup()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.minimized)
    }

    func testNothingMoreComesOfACallThatWasHungUp() async {
        let calls = CallController.fake()
        calls.call(peer: "kim", name: "Kim")
        await wait("rings") { calls.shown?.phase == .ringing }
        calls.hangup()
        try? await Task.sleep(nanoseconds: 1_200_000_000)
        XCTAssertNil(calls.shown)
        // The next one runs its own course.
        calls.call(peer: "sam", name: "Sam")
        await wait("talks") { calls.shown?.phase == .talking }
        XCTAssertEqual(calls.shown?.name, "Sam")
    }

    func testKimCallsOnce() async {
        let calls = CallController.fake(incoming: true)
        calls.setInFront(true)
        await wait("Kim calls") { calls.shown?.phase == .incoming }
        XCTAssertEqual(calls.shown?.name, "Kim")
        XCTAssertTrue(calls.pageOpen, "nobody else shows it here")
        calls.answer()
        await wait("talks") { calls.shown?.phase == .talking }
        calls.hangup()
        calls.setInFront(false)
        calls.setInFront(true)
        try? await Task.sleep(nanoseconds: 1_300_000_000)
        XCTAssertNil(calls.shown)
    }

    func testDeclining() async {
        let calls = CallController.fake(incoming: true)
        calls.setInFront(true)
        await wait("Kim calls") { calls.shown?.phase == .incoming }
        calls.decline()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.pageOpen)
    }

    func testWithoutCallsNothingIsSupported() async {
        let calls = CallController.none()
        calls.setInFront(true)
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertFalse(calls.supported)
        XCTAssertNil(calls.shown)
    }
}
