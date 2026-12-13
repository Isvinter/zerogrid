import XCTest
@testable import ZeroGridTrail

@MainActor
final class SyncGraceTests: XCTestCase {
    private final class FakeBackground: BackgroundTime {
        var begun = 0
        var ended: [Int] = []
        var expire: (() -> Void)?
        var refuses = false

        func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
            if refuses { return nil }
            begun += 1
            expire = expired
            return begun
        }

        func endBackgroundTask(_ id: Int) { ended.append(id) }
    }

    private let background = FakeBackground()
    /// The questions whether something can go up, to be answered by the test.
    private var questions: [@MainActor (Bool) -> Void] = []
    /// The short waits, to be ended by the test.
    private var waits: [@MainActor () -> Void] = []
    private var paused = 0

    private func grace(_ phase: String = "idle") -> SyncGrace {
        let grace = SyncGrace(
            background: background,
            pending: { [unowned self] answer in
                XCTAssertEqual(background.begun - background.ended.count, 1, "the time is taken first")
                questions.append(answer)
            },
            pause: { [unowned self] in paused += 1 },
            wait: { [unowned self] over in waits.append(over) })
        grace.told(phase: phase)
        return grace
    }

    private func answer(_ number: Int, _ canGoUp: Bool) {
        guard questions.indices.contains(number) else { return XCTFail("not asked") }
        questions[number](canGoUp)
    }

    private func endWait(_ number: Int) {
        guard waits.indices.contains(number) else { return XCTFail("no wait \(number)") }
        waits[number]()
    }

    /// In the background with something that can go up.
    private func waiting(_ phase: String) -> SyncGrace {
        let grace = grace(phase)
        grace.entered()
        questions.last?(true)
        return grace
    }

    func testPausesAtOnceWithNothingPending() {
        for phase in ["idle", "retrying", "running", "off"] {
            let before = paused
            let grace = grace(phase)
            grace.entered()
            XCTAssertEqual(paused, before, "not before the answer")
            questions.last?(false)
            XCTAssertEqual(paused, before + 1, phase)
            XCTAssertEqual(background.ended.count, background.begun)
        }
        XCTAssertTrue(waits.isEmpty)
    }

    func testPausesOnceARoundEndedAndNoneFollows() {
        let grace = waiting("running")
        XCTAssertTrue(waits.isEmpty, "a round runs")
        grace.told(phase: "running")
        XCTAssertTrue(waits.isEmpty)
        grace.told(phase: "idle")
        XCTAssertEqual(paused, 0, "another may follow")
        XCTAssertEqual(waits.count, 1)
        grace.told(phase: "idle")
        XCTAssertEqual(waits.count, 1, "the wait goes on")
        endWait(0)
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(background.ended, [1])
        endWait(0)
        XCTAssertEqual(paused, 1)
    }

    /// A round makes way for the next one between two files and then says "idle".
    func testARoundThatFollowsKeepsItGoing() {
        let grace = waiting("running")
        grace.told(phase: "idle")
        grace.told(phase: "running")
        endWait(0)
        XCTAssertEqual(paused, 0, "the wait of an earlier round")
        grace.told(phase: "idle")
        XCTAssertEqual(waits.count, 2)
        endWait(0)
        XCTAssertEqual(paused, 0)
        endWait(1)
        XCTAssertEqual(paused, 1)
    }

    func testGoesOnWhileTheCoreRetries() {
        let grace = waiting("idle")
        XCTAssertEqual(waits.count, 1)
        grace.told(phase: "retrying")
        endWait(0)
        XCTAssertEqual(paused, 0)
        grace.told(phase: "off")
        endWait(1)
        XCTAssertEqual(paused, 1, "no round comes without access")
    }

    func testGoesOnWhileAttachmentsAreBeingSent() {
        let grace = grace()
        grace.sending(true)
        grace.entered()
        answer(0, false)
        XCTAssertEqual(paused, 0, "what is being prepared is not stored yet")
        grace.told(phase: "running")
        grace.told(phase: "idle")
        XCTAssertTrue(waits.isEmpty, "the next picture comes")
        grace.sending(false)
        XCTAssertEqual(waits.count, 1, "its round may still begin")
        grace.told(phase: "running")
        grace.told(phase: "idle")
        endWait(0)
        XCTAssertEqual(paused, 0)
        endWait(1)
        XCTAssertEqual(paused, 1)
    }

    func testSendingThatEndsBeforeTheAnswerCounts() {
        let grace = grace()
        grace.sending(true)
        grace.entered()
        grace.sending(false)
        answer(0, false)
        XCTAssertEqual(paused, 0, "the answer may be older than the picture")
        XCTAssertEqual(waits.count, 1)
        endWait(0)
        XCTAssertEqual(paused, 1)
    }

    func testSendingThatBeginsBeforeTheAnswerCounts() {
        let grace = grace()
        grace.entered()
        grace.sending(true)
        answer(0, false)
        XCTAssertEqual(paused, 0)
        grace.sending(false)
        endWait(0)
        XCTAssertEqual(paused, 1)
    }

    func testPausesWhenTheTimeIsUp() {
        let grace = waiting("running")
        background.expire?()
        XCTAssertEqual(paused, 1)
        XCTAssertEqual(background.ended, [1])
        grace.told(phase: "idle")
        XCTAssertTrue(waits.isEmpty)
    }

    func testPausesAtOnceWithoutTime() {
        background.refuses = true
        let grace = grace("running")
        grace.entered()
        XCTAssertEqual(paused, 1)
        XCTAssertTrue(questions.isEmpty)
        XCTAssertEqual(background.ended, [])
    }

    func testComingBackEndsTheTimeWithoutAPause() {
        let grace = waiting("idle")
        grace.left()
        XCTAssertEqual(paused, 0)
        XCTAssertEqual(background.ended, [1])
        endWait(0)
        XCTAssertEqual(paused, 0, "the wait was for the time before")
    }

    /// Answers and waits of one time in the background do nothing in front nor in the next.
    func testLateAnswersDoNothing() {
        let grace = grace("running")
        grace.entered()
        grace.left()
        answer(0, false)
        XCTAssertEqual(paused, 0)
        grace.entered()
        XCTAssertEqual(background.begun, 2, "the next time starts anew")
        answer(0, false)
        XCTAssertEqual(paused, 0)
        answer(1, true)
        grace.told(phase: "idle")
        grace.left()
        grace.entered()
        answer(2, true)
        endWait(0)
        XCTAssertEqual(paused, 0)
        endWait(1)
        XCTAssertEqual(paused, 1)
    }

    func testTheTimeIsGivenBackOnce() {
        let grace = waiting("idle")
        grace.entered()
        XCTAssertEqual(background.begun, 1, "taken once")
        background.expire?()
        endWait(0)
        grace.left()
        background.expire?()
        XCTAssertEqual(background.ended, [1])
        XCTAssertEqual(paused, 1)
    }

    // MARK: What can go up

    private func status(
        _ phase: String = "idle", entries: UInt64 = 0, uploads: UInt64 = 0, heldBack: UInt64 = 0, problems: UInt64 = 0
    ) -> SyncInfo {
        SyncInfo(
            phase: phase, lastOkMs: nil, problem: "", entries: entries, uploads: uploads, downloads: 0, elsewhere: 0,
            problems: problems, heldBack: heldBack)
    }

    func testRefusedAndHeldBackDoNotCount() {
        for phase in ["idle", "retrying"] {
            XCTAssertFalse(SyncGrace.canGoUp(messages: 1, status(phase, problems: 1)), "refused, \(phase)")
            XCTAssertFalse(SyncGrace.canGoUp(messages: 1, status(phase, uploads: 2, heldBack: 2)), "Wi-Fi, \(phase)")
            XCTAssertTrue(SyncGrace.canGoUp(messages: 1, status(phase, entries: 1)), phase)
            XCTAssertTrue(SyncGrace.canGoUp(messages: 1, status(phase, uploads: 3, heldBack: 2)), phase)
            XCTAssertFalse(SyncGrace.canGoUp(messages: 0, status(phase, entries: 1, uploads: 3)), "no message")
        }
        XCTAssertTrue(SyncGrace.canGoUp(messages: 1, status("running", uploads: 1, heldBack: 2)), "it may be at it")
        XCTAssertFalse(SyncGrace.canGoUp(messages: 1, status("off", entries: 1)), "no access")
    }
}
