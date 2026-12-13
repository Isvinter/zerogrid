import XCTest
@testable import ZeroGridTrail

@MainActor
final class SyncGraceTests: XCTestCase {
    private final class FakeBackground: BackgroundTime {
        var begun = 0
        var ended: [Int] = []
        var expire: (() -> Void)?

        func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int {
            begun += 1
            expire = expired
            return begun
        }

        func endBackgroundTask(_ id: Int) { ended.append(id) }
    }

    private let background = FakeBackground()
    private var pending = true
    private var asked = 0
    private var paused = 0

    private func grace() -> SyncGrace {
        SyncGrace(
            background: background,
            pending: { [unowned self] in
                asked += 1
                return pending
            },
            pause: { [unowned self] in
                XCTAssertEqual(background.ended.count, max(0, background.begun - 1), "paused within the time")
                paused += 1
            })
    }

    func testPausesAtOnceWithNothingPending() {
        pending = false
        let grace = grace()
        grace.entered()
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(background.begun, 0, "no time is taken")
        grace.settled()
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(asked, 1, "nothing is asked while no time runs")
    }

    func testWaitsUntilTheFilesAreUp() {
        let grace = grace()
        grace.entered()
        XCTAssertEqual(background.begun, 1)
        grace.settled()
        XCTAssertEqual(paused, 0, "something still waits")
        XCTAssertEqual(background.ended, [])
        pending = false
        grace.settled()
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(background.ended, [1])
    }

    func testPausesWhenTheTimeIsUp() {
        let grace = grace()
        grace.entered()
        background.expire?()
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(background.ended, [1])
    }

    func testComingBackEndsTheTimeWithoutAPause() {
        let grace = grace()
        grace.entered()
        grace.left()
        XCTAssertEqual(paused, 0)
        XCTAssertEqual(background.ended, [1])
        pending = false
        grace.settled()
        XCTAssertEqual(paused, 0, "in front nothing pauses")

        // The next time in the background starts anew.
        pending = true
        grace.entered()
        XCTAssertEqual(background.begun, 2)
    }

    func testTheTimeIsGivenBackOnce() {
        let grace = grace()
        grace.entered()
        grace.entered()
        XCTAssertEqual(background.begun, 1, "taken once")
        background.expire?()
        pending = false
        grace.settled()
        grace.left()
        background.expire?()
        XCTAssertEqual(background.ended, [1])
        XCTAssertEqual(paused, 1)
    }
}
