import XCTest
@testable import ZeroGridTrail

@MainActor
private final class Log: CallSystemDelegate {
    var events: [String] = []
    func systemStarted(_ id: UUID) { events.append("started") }
    func systemAnswered(_ id: UUID) { events.append("answered") }
    func systemEnded(_ id: UUID) { events.append("ended") }
    func systemMuted(_ id: UUID, _ on: Bool) { events.append("muted \(on)") }
    func systemAudio(active: Bool) { events.append("audio \(active)") }
    func systemReset() { events.append("reset") }
}

@MainActor
final class AppCallSystemTests: XCTestCase {
    private var system: AppCallSystem!
    private var log: Log!

    override func setUp() async throws {
        system = AppCallSystem(audio: nil)
        log = Log()
        system.delegate = log
    }

    func testAnOwnCall() {
        let id = UUID()
        system.start(id, name: "Kim")
        system.connecting(id)
        system.connected(id)
        system.setMuted(id, true)
        system.end(id)
        system.end(id)
        XCTAssertEqual(log.events, ["started", "audio true", "muted true", "ended", "audio false"])
    }

    func testAnIncomingCallTakesTheAudioOnlyOnceAnswered() async {
        let id = UUID()
        let shown = await system.ring(id, name: "Kim")
        XCTAssertTrue(shown)
        XCTAssertEqual(log.events, [])
        system.answer(id)
        system.ended(id, .remote)
        XCTAssertEqual(log.events, ["answered", "audio true", "audio false"], "no word of the end from here")
    }

    func testDecliningTouchesNoAudio() async {
        let id = UUID()
        _ = await system.ring(id, name: "Kim")
        system.end(id)
        system.answer(id)
        XCTAssertEqual(log.events, ["ended"])
    }

    func testThereIsOneCallAtATime() {
        let id = UUID()
        var shows: [Bool] = []
        for id in [id, id, UUID()] { system.ringNow(id, name: "ZeroGrid") { shows.append($0) } }
        XCTAssertEqual(shows, [true, true, false])
        system.answer(id)
        XCTAssertEqual(log.events, ["answered", "audio true"])
    }
}
