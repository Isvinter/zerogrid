import XCTest
@testable import ZeroGridTrail

/// "Zählt in meiner Statistik" of a tour taken over from a message.
@MainActor
final class TrackCountsTests: XCTestCase {
    private var sandbox: Sandbox!
    private let suite = "TrackCountsTests"

    override func setUp() async throws {
        sandbox = try Sandbox()
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        sandbox.remove()
    }

    private func set(_ on: Bool, _ tracks: TracksController) async {
        let told = expectation(description: "the statistics hear of it")
        tracks.onCountsChanged = { told.fulfill() }
        tracks.setCountsInStats(on)
        XCTAssertEqual(tracks.countsInStats, on, "at once")
        await fulfillment(of: [told], timeout: 5)
    }

    /// Off the main thread; afterwards the switch shows what the core has.
    func testShowsWhatTheCoreHas() async throws {
        let tracks = try RecordedTrack(sandbox, suite: suite).tracks
        XCTAssertTrue(tracks.countsInStats)
        tracks.storeCounts = { _, on in
            XCTAssertFalse(Thread.isMainThread)
            return (.success(()), on)
        }
        await set(false, tracks)
        XCTAssertFalse(tracks.countsInStats)
        XCTAssertNil(tracks.message)
    }

    /// An own tour always counts: the core refuses, and the switch goes back.
    func testARefusalPutsTheSwitchBack() async throws {
        let tracks = try RecordedTrack(sandbox, suite: suite).tracks
        await set(false, tracks)
        XCTAssertTrue(tracks.countsInStats)
        XCTAssertNotNil(tracks.message)
    }
}
