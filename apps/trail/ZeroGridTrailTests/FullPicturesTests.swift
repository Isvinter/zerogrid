import Combine
import XCTest
@testable import ZeroGridTrail

/// "Bilder in voller Auflösung senden" on the page "Konto".
@MainActor
final class FullPicturesTests: XCTestCase {
    private final class NoTime: BackgroundTime {
        func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? { nil }
        func endBackgroundTask(_ id: Int) {}
    }

    private var sandbox: Sandbox!

    override func setUp() async throws {
        sandbox = try Sandbox()
    }

    override func tearDown() async throws {
        sandbox.remove()
    }

    private func controller() -> SyncController {
        SyncController(
            core: sandbox.host.core, changes: Empty().eraseToAnyPublisher(), tours: Empty().eraseToAnyPublisher(),
            routes: Empty().eraseToAnyPublisher(), pack: Empty().eraseToAnyPublisher(),
            messages: Empty().eraseToAnyPublisher(), background: NoTime())
    }

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    func testTheSwitchIsKept() async throws {
        let core = sandbox.host.core
        let sync = controller()
        XCTAssertFalse(sync.fullPictures)
        sync.setFullPictures(true)
        XCTAssertTrue(sync.fullPictures, "at once")
        await wait("stored") { (try? core.messageFullPictures()) == true }
        XCTAssertNil(sync.error)

        let next = controller()
        next.readFullPictures()
        await wait("read") { next.fullPictures }
    }

    /// A reading that began before the switch was tapped does not turn it back.
    func testTheLastTapCounts() async throws {
        let core = sandbox.host.core
        let sync = controller()
        sync.readFullPictures()
        sync.setFullPictures(true)
        sync.setFullPictures(false)
        sync.setFullPictures(true)
        await wait("stored") { (try? core.messageFullPictures()) == true }
        try? await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertTrue(sync.fullPictures)
        XCTAssertEqual(try core.messageFullPictures(), true)
    }
}
