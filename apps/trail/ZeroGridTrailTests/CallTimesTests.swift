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

    func testTwoRestartsInARow() {
        var times = connected()
        times.brokeOff(at: 20)
        times.restartBegan(at: 21)
        times.restartDescribed()
        times.restartBegan(at: 25)
        XCTAssertEqual(times.connected(at: 26), [.restart(5000), .restart(1000), .break(6000)])

        // The first one still counts when the second fails or is not through yet.
        times.restartBegan(at: 30)
        times.restartDescribed()
        times.restartBegan(at: 31)
        XCTAssertEqual(times.pathChanged(at: 32), [.restart(2000)])
        times.restartFailed()
        XCTAssertEqual(times.connected(at: 40), [])
    }
}
