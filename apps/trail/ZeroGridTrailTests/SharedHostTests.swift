import XCTest

@testable import ZeroGridTrail

/// The core is opened by whoever comes first, the app delegate or the screen, and only once.
final class SharedHostTests: XCTestCase {
    private final class Host {}
    private struct NotYet: Error {}

    func testOpensOnceForTwoThreads() {
        let lock = NSLock()
        var opened = 0
        var got: [Host] = []
        let once = OpenedOnce<Host> {
            lock.withLock { opened += 1 }
            // Long enough for the other thread to ask meanwhile.
            Thread.sleep(forTimeInterval: 0.2)
            return Host()
        }
        let both = DispatchGroup()
        for _ in 0..<2 {
            both.enter()
            Thread {
                let host = try? once.get()
                lock.withLock { if let host { got.append(host) } }
                both.leave()
            }.start()
        }
        XCTAssertEqual(both.wait(timeout: .now() + 5), .success)

        XCTAssertEqual(opened, 1)
        XCTAssertEqual(got.count, 2)
        XCTAssertTrue(got.first === got.last)
    }

    func testAFailedOpeningIsTriedAgain() throws {
        var tries = 0
        let once = OpenedOnce<Host> {
            tries += 1
            if tries == 1 { throw NotYet() }
            return Host()
        }

        XCTAssertThrowsError(try once.get())
        let host = try once.get()

        XCTAssertTrue(try once.get() === host)
        XCTAssertEqual(tries, 2)
    }
}
