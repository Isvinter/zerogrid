import Combine
import XCTest
@testable import ZeroGridTrail

/// A stand-in for `setTrackExtraLoad`: it notes each call; with `hold()` a call waits for `release()` on its
/// own thread, so that the test sees what happens while it runs. With `core` it then stores in the real core
/// (the controller reads the tour anew afterwards); without, it answers `answer` and stores nothing.
private final class FakeLoadStore: @unchecked Sendable {
    private let lock = NSLock()
    private var _calls: [(id: String, grams: UInt32?)] = []
    private var _onMain = false
    private var _answer: Result<TourEnergyInfo, Error>
    private var gate: DispatchSemaphore?
    private let core: CoreApp?

    init(_ answer: Result<TourEnergyInfo, Error>, core: CoreApp? = nil) {
        _answer = answer
        self.core = core
    }

    var calls: [(id: String, grams: UInt32?)] { lock.withLock { _calls } }
    /// A call ran on the main thread.
    var onMain: Bool { lock.withLock { _onMain } }

    func hold() { lock.withLock { gate = DispatchSemaphore(value: 0) } }
    func release() { lock.withLock { gate }?.signal() }

    func store(_ id: String, _ grams: UInt32?) throws -> TourEnergyInfo {
        let (gate, answer) = lock.withLock {
            _calls.append((id, grams))
            if Thread.isMainThread { _onMain = true }
            return (self.gate, _answer)
        }
        gate?.wait()
        if let core { return try core.setTrackExtraLoad(id: id, grams: grams) }
        return try answer.get()
    }
}

/// The energy and "Zusatzgewicht" of the tour that is open.
@MainActor
final class TourEnergyTests: XCTestCase {
    private var sandbox: Sandbox!
    private let suite = "TourEnergyTests"

    override func setUp() async throws {
        sandbox = try Sandbox()
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        sandbox.remove()
    }

    /// A recorded hike (energy model, so the extra load is asked), and a controller that hears the body data.
    private func hike() throws -> TrackSummary {
        try RecordedTrack(sandbox, suite: suite).track
    }

    private func controller() -> TracksController {
        TracksController(
            core: sandbox.host.core, overlay: nil, recordingChanges: Empty().eraseToAnyPublisher(),
            bodyChanges: sandbox.host.bodyChanges)
    }

    private func opened(_ track: TrackSummary) throws -> TracksController {
        let tracks = controller()
        tracks.open(track)
        let view = try XCTUnwrap(tracks.selected)
        XCTAssertTrue(view.energy.asksLoad, "a hike asks for the extra load")
        return tracks
    }

    /// Body data that are complete: the tours get a number.
    private func saveBody() throws {
        _ = try sandbox.host.core.bodySave(
            fields: BodyFieldsInfo(sex: "male", birthYear: 1985, heightCm: 178, bikeKg: 14, weightKg: 70),
            todayStartMs: BodyInput.todayStartMs(Date(), calendar: .current))
    }

    private func energy(load: UInt32?) -> TourEnergyInfo {
        TourEnergyInfo(
            status: "no_body", netKcal: nil, netKj: nil, grossKcal: nil, sections: [nil], partial: false,
            extraLoadG: load, asksLoad: true, loadActivity: "hike")
    }

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    /// Leaving the field stores what was typed; the core's answer is the energy of the tour and the field
    /// shows the load as the core has it. The same value again makes no call.
    func testCommitStoresTheLoadAndTakesTheAnswer() async throws {
        let track = try hike()
        let tracks = try opened(track)
        XCTAssertEqual(tracks.loadText, "")
        tracks.loadFocus(true)
        tracks.loadText = " 3,5 "
        tracks.loadFocus(false)
        XCTAssertTrue(tracks.loadStoring)
        await wait("stored") { !tracks.loadStoring }
        XCTAssertNil(tracks.loadError)
        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 3_500)
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 3_500)
        XCTAssertEqual(tracks.loadText, "3,5")

        // From here a stand-in: the same value again, also written otherwise, is not sent.
        let fake = FakeLoadStore(.success(energy(load: 1_000)), core: sandbox.host.core)
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadText = "3.5"
        tracks.commitLoad()
        XCTAssertFalse(tracks.loadStoring)
        XCTAssertTrue(fake.calls.isEmpty)
        // Another one is, off the main thread.
        tracks.loadText = "1"
        tracks.commitLoad()
        await wait("stored again") { !tracks.loadStoring }
        XCTAssertEqual(fake.calls.count, 1)
        XCTAssertEqual(fake.calls.first?.id, track.id)
        XCTAssertEqual(fake.calls.first?.grams, 1_000)
        XCTAssertFalse(fake.onMain)
        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 1_000)
        XCTAssertEqual(tracks.loadText, "1")
    }

    /// No number: the hint below the field, the input stays, nothing goes to the core.
    func testAnInvalidLoadIsNotSent() throws {
        let tracks = try opened(try hike())
        let fake = FakeLoadStore(.success(energy(load: 1_000)))
        tracks.storeLoad = { try fake.store($0, $1) }
        for typed in ["abc", "3,55", "-1"] {
            tracks.loadText = typed
            tracks.commitLoad()
            XCTAssertEqual(tracks.loadError, "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.", typed)
            XCTAssertEqual(tracks.loadText, typed)
            XCTAssertFalse(tracks.loadStoring)
        }
        XCTAssertTrue(fake.calls.isEmpty)
        XCTAssertNil(tracks.selected?.energy.extraLoadG)
    }

    /// Above 100 kg the core refuses: its range below the field, the input stays, also when the tour is
    /// read again, and nothing is stored.
    func testARefusedLoadKeepsTheTextAndTellsTheRange() async throws {
        let track = try hike()
        let tracks = try opened(track)
        tracks.loadText = "101"
        tracks.commitLoad()
        await wait("answered") { !tracks.loadStoring }
        XCTAssertEqual(tracks.loadError, "Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.")
        XCTAssertEqual(tracks.loadText, "101")
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
        tracks.energyChanged()
        XCTAssertEqual(tracks.loadText, "101")
        XCTAssertNotNil(tracks.loadError)
    }

    /// Body data saved while the tour is open: the tour is read again without opening it, and a chosen
    /// section stays chosen.
    func testABodyChangeRereadsTheOpenTour() async throws {
        let tracks = try opened(try hike())
        XCTAssertEqual(tracks.selected?.energy.status, "no_body")
        tracks.setEditing(true)
        let first = try XCTUnwrap(tracks.selected?.sections.first)
        tracks.select(.track(Int(first.index)))
        try saveBody()
        await wait("read again") { tracks.selected?.energy.status != "no_body" }
        XCTAssertEqual(tracks.selectedSection, .track(Int(first.index)))
    }

    /// The save question stores the extra load of the track just ended, whose page may be open: read again as
    /// the app does when the recording tells `onTracksChanged`, the page shows the load.
    func testALoadStoredElsewhereShowsOnTheOpenTour() throws {
        let track = try hike()
        let tracks = try opened(track)
        XCTAssertEqual(tracks.loadText, "")
        _ = try sandbox.host.core.setTrackExtraLoad(id: track.id, grams: 4_000)

        tracks.refresh()
        tracks.energyChanged()

        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 4_000)
        XCTAssertEqual(tracks.loadText, "4")
    }

    /// What is typed into "Zusatzgewicht" stays when the tour is read again; so does what is being stored.
    func testTypingSurvivesAReread() async throws {
        let tracks = try opened(try hike())
        tracks.loadFocus(true)
        tracks.loadText = "7"
        try saveBody()
        await wait("read again") { tracks.selected?.energy.status != "no_body" }
        XCTAssertEqual(tracks.loadText, "7")

        // Left: it is stored; while that runs a reading does not put the old value back.
        let fake = FakeLoadStore(.success(energy(load: 7_000)), core: sandbox.host.core)
        fake.hold()
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadFocus(false)
        XCTAssertTrue(tracks.loadStoring)
        tracks.energyChanged()
        XCTAssertEqual(tracks.loadText, "7")
        fake.release()
        await wait("stored") { !tracks.loadStoring }
        XCTAssertEqual(tracks.loadText, "7")
        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 7_000)
    }

    /// The answer for a tour that is no longer open changes nothing of the one opened since.
    func testAnotherTourOpenedMeanwhileGetsNoStaleAnswer() async throws {
        let first = try hike()
        let second = try hike()
        XCTAssertNotEqual(first.id, second.id)
        let tracks = try opened(first)
        let fake = FakeLoadStore(.success(energy(load: 5_000)))
        fake.hold()
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadText = "5"
        tracks.commitLoad()
        XCTAssertTrue(tracks.loadStoring)
        tracks.open(second)
        XCTAssertEqual(tracks.loadText, "")
        fake.release()
        await wait("answered") { !tracks.loadStoring }
        XCTAssertEqual(tracks.selected?.summary.id, second.id)
        XCTAssertNil(tracks.selected?.energy.extraLoadG)
        XCTAssertEqual(tracks.loadText, "")
        XCTAssertNil(tracks.loadError)
        XCTAssertEqual(fake.calls.first?.id, first.id)
    }

    /// The tour opened again while its store runs: once the store answers, the field shows what the core
    /// holds, like the line "Energie".
    func testReopeningDuringAStoreShowsWhatTheCoreHolds() async throws {
        let track = try hike()
        let tracks = try opened(track)
        let fake = FakeLoadStore(.success(energy(load: nil)), core: sandbox.host.core)
        fake.hold()
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadText = "5"
        tracks.commitLoad()
        tracks.open(track)
        XCTAssertEqual(tracks.loadText, "", "what the core held on opening")
        fake.release()
        await wait("answered") { !tracks.loadStoring }
        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 5_000)
        XCTAssertEqual(tracks.loadText, "5")
    }

    /// An answer computed before body data came is not shown: the tour is read anew after the store.
    func testAStoreAnswerDoesNotBringBackOldBodyData() async throws {
        let tracks = try opened(try hike())
        let fake = FakeLoadStore(.success(energy(load: 2_000)))
        fake.hold()
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadText = "2"
        tracks.commitLoad()
        try saveBody()
        await wait("read again") { tracks.selected?.energy.status != "no_body" }
        // The stand-in still answers "no_body", as a store that ran before the body data.
        fake.release()
        await wait("answered") { !tracks.loadStoring }
        XCTAssertNotEqual(tracks.selected?.energy.status, "no_body")
    }

    /// "‹ Touren" while "Zusatzgewicht" has the keyboard: what was typed is stored for that tour.
    func testClosingWhileTypingStoresTheLoad() async throws {
        let track = try hike()
        let tracks = try opened(track)
        let fake = FakeLoadStore(.success(energy(load: nil)), core: sandbox.host.core)
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadFocus(true)
        tracks.loadText = "4"
        tracks.close()
        XCTAssertFalse(tracks.loadTyping)
        await wait("stored") { !tracks.loadStoring }
        XCTAssertEqual(fake.calls.count, 1)
        XCTAssertEqual(fake.calls.first?.id, track.id)
        XCTAssertEqual(fake.calls.first?.grams, 4_000)
        XCTAssertNil(tracks.selected)
        XCTAssertEqual(tracks.loadText, "")
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 4_000)
    }

    /// The page of the tour goes while the field has the keyboard ("Körperdaten fehlen" opens the
    /// settings): what was typed is stored, and later readings fill the field again.
    func testTheFieldGoingWhileTypingStoresTheLoad() async throws {
        let track = try hike()
        let tracks = try opened(track)
        var wanted = 0
        tracks.onWantsBody = { wanted += 1 }
        tracks.loadFocus(true)
        tracks.loadText = "6"
        tracks.onWantsBody?()
        // The view tells that the field went.
        tracks.loadFieldGone()
        XCTAssertEqual(wanted, 1)
        XCTAssertFalse(tracks.loadTyping)
        await wait("stored") { !tracks.loadStoring }
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 6_000)
        XCTAssertEqual(tracks.selected?.energy.extraLoadG, 6_000)
        // Leaving it with no number tells so; the same value again takes the hint away.
        tracks.loadText = "x"
        tracks.loadFocus(true)
        tracks.loadFieldGone()
        XCTAssertEqual(tracks.loadError, TracksController.loadInvalid)
        tracks.loadText = "6"
        tracks.commitLoad()
        XCTAssertNil(tracks.loadError)
        // Not typed into, not stored, no error: a reading puts the stored value in again.
        tracks.loadText = "9"
        try saveBody()
        await wait("read again") { tracks.selected?.energy.status != "no_body" }
        XCTAssertEqual(tracks.loadText, "6", "the field is no longer held")
        // Gone without the keyboard: nothing is sent.
        let fake = FakeLoadStore(.success(energy(load: nil)))
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadFieldGone()
        XCTAssertTrue(fake.calls.isEmpty)
    }

    /// Text that is no number when another tour opens: nothing is stored, and the next tour gets no error.
    func testAnInvalidLoadWhenLeavingAttachesNothingToTheNextTour() throws {
        let first = try hike()
        let second = try hike()
        let tracks = try opened(first)
        let fake = FakeLoadStore(.success(energy(load: nil)))
        tracks.storeLoad = { try fake.store($0, $1) }
        tracks.loadFocus(true)
        tracks.loadText = "abc"
        tracks.open(second)
        XCTAssertEqual(tracks.selected?.summary.id, second.id)
        XCTAssertTrue(fake.calls.isEmpty)
        XCTAssertNil(tracks.loadError)
        XCTAssertEqual(tracks.loadText, "")
        XCTAssertFalse(tracks.loadTyping)
    }

    /// " · ca. 120 kcal" of a section: only where the energy has a value for it.
    func testSectionEnergyOnlyWhereThereIsOne() throws {
        let tracks = try opened(try hike())
        var view = try XCTUnwrap(tracks.selected)
        let section = try XCTUnwrap(view.sections.first)
        view.energy = .fixture(status: "value", netKcal: 120, netKj: 500, sections: [120])
        XCTAssertEqual(TourFacts.sectionEnergy(view, section), "ca. 120 kcal")
        view.energy = .fixture(status: "value", netKcal: 120, netKj: 500, sections: [nil])
        XCTAssertNil(TourFacts.sectionEnergy(view, section))
        // The list is shorter than the sections: nothing.
        view.energy = .fixture(status: "value", netKcal: 120, netKj: 500, sections: [])
        XCTAssertNil(TourFacts.sectionEnergy(view, section))
    }
}
