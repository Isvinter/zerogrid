import XCTest

@testable import ZeroGridTrail

/// The core is opened by whoever comes first, the app delegate or the screen, and only once.
final class SharedHostTests: XCTestCase {
    private final class Host {}
    private struct NotYet: Error {}

    /// What the threads did.
    private final class Tally: @unchecked Sendable {
        private let lock = NSLock()
        private var _opened = 0
        private var _got: [Host] = []

        var opened: Int { lock.withLock { _opened } }
        var got: [Host] { lock.withLock { _got } }
        func open() { lock.withLock { _opened += 1 } }
        func get(_ host: Host) { lock.withLock { _got.append(host) } }
    }

    func testOpensOnceForTwoThreads() {
        let tally = Tally()
        let once = OpenedOnce<Host> {
            tally.open()
            // Long enough for the other thread to ask meanwhile.
            Thread.sleep(forTimeInterval: 0.2)
            return Host()
        }
        let both = DispatchGroup()
        for _ in 0..<2 {
            both.enter()
            Thread {
                if let host = try? once.get() { tally.get(host) }
                both.leave()
            }.start()
        }
        XCTAssertEqual(both.wait(timeout: .now() + 5), .success)

        XCTAssertEqual(tally.opened, 1)
        XCTAssertEqual(tally.got.count, 2)
        XCTAssertTrue(tally.got.first === tally.got.last)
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
