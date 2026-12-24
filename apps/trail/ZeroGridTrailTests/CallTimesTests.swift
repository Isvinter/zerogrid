import XCTest
@testable import ZeroGridTrail

final class CallTimesTests: XCTestCase {
    /// Opened at 10 s, connected half a second later.
    private func connected() -> CallTimes {
        var times = CallTimes(opened: 10)
        XCTAssertEqual(times.connected(at: 10.5), [.opening(500)])
        return times
    }

    func testABreakAfterTheRestart() {
        var times = connected()
        times.restartBegan(at: 20)
        times.brokeOff(at: 21)
        times.brokeOff(at: 22)  // first `disconnected`, then `failed`
        times.restartDescribed()
        XCTAssertEqual(times.pathChanged(at: 22.5), [], "it ends with `connected`")
        XCTAssertEqual(times.connected(at: 23), [.restart(3000), .break(2000)])
        XCTAssertEqual(times.connected(at: 30), [])
    }

    func testARestartWithoutABreak() {
        var times = connected()
        times.restartBegan(at: 20)
        XCTAssertEqual(times.pathChanged(at: 20.5), [], "still the old connection")
        times.restartDescribed()
        XCTAssertEqual(times.pathChanged(at: 21), [.restart(1000)])
        // It is over: neither a later change nor a later break counts from it.
        XCTAssertEqual(times.pathChanged(at: 40), [])
        XCTAssertEqual(times.connected(at: 50), [])
        times.brokeOff(at: 60)
        XCTAssertEqual(times.connected(at: 61), [.break(1000)])
    }

    func testAFailedRestartIsForgotten() {
        var times = connected()
        times.restartBegan(at: 20)
        times.restartFailed()
        XCTAssertEqual(times.connected(at: 50), [])
        times.brokeOff(at: 60)
        XCTAssertEqual(times.connected(at: 62), [.break(2000)])
    }

    /// A change of the network often makes the core restart twice in a row.
    func testRestartsCloseTogetherAreOne() {
        var times = connected()
        XCTAssertTrue(times.restartBegan(at: 20))
        times.restartDescribed()
        XCTAssertFalse(times.restartBegan(at: 20.4))
        XCTAssertFalse(times.restartBegan(at: 23))
        times.restartDescribed()
        XCTAssertEqual(times.pathChanged(at: 23.5), [.restart(3500)])
        XCTAssertEqual(times.connected(at: 30), [])

        // Also when the second comes to nothing: the first is still under way.
        XCTAssertTrue(times.restartBegan(at: 40))
        times.restartDescribed()
        XCTAssertFalse(times.restartBegan(at: 41))
        times.restartFailed()
        XCTAssertEqual(times.pathChanged(at: 42), [.restart(2000)])

        // After its end a new one begins at once.
        XCTAssertTrue(times.restartBegan(at: 42.5))
    }

    func testARestartWithoutAnEndDoesNotCountForTheNext() {
        var times = connected()
        XCTAssertTrue(times.restartBegan(at: 20))
        times.restartDescribed()
        XCTAssertTrue(times.restartBegan(at: 24))
        times.restartDescribed()
        XCTAssertEqual(times.pathChanged(at: 25), [.restart(1000)])
    }

    func testTwoRestartsInARow() {
        var times = connected()
        times.brokeOff(at: 20)
        times.restartBegan(at: 21)
        times.restartDescribed()
        times.restartBegan(at: 25)
        XCTAssertEqual(times.connected(at: 26), [.restart(1000), .break(6000)])

        // The first one still counts when the second fails or is not through yet.
        times.restartBegan(at: 30)
        times.restartDescribed()
        times.restartBegan(at: 31)
        XCTAssertEqual(times.pathChanged(at: 32), [.restart(2000)])
        times.restartFailed()
        XCTAssertEqual(times.connected(at: 40), [])
    }
}
