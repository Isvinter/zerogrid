import XCTest
@testable import ZeroGridTrail

/// A stand-in for the core's transfer calls. `sendTours` can be held until the
/// test lets it go, so that the test sees what happens while it runs.
private final class FakeTransferCore: TransferCore, @unchecked Sendable {
    private let lock = NSLock()
    private var _paired: PairedBaseInfo?
    private var _transfers: [TourTransferInfo] = []
    private var _calls: [String] = []
    private var _pairedNames: [String] = []
    private var _sent: [([TourToSendInput], Bool)] = []
    private var _sendResult: Result<SendSummaryInfo, Error> = .success(SendSummaryInfo(tours: [], stopped: nil))
    private var _pairResult: Result<PairedBaseInfo, Error>?
    private var _refreshChanges = false
    let outbox: URL
    /// Held: `sendTours` waits for `release()`.
    var hold = false
    private let gate = DispatchSemaphore(value: 0)
    /// Called inside `sendTours`, on its thread, before it returns.
    var whileSending: (@Sendable () -> Void)?

    init(outbox: URL = FileManager.default.temporaryDirectory.appendingPathComponent("outbox-test")) {
        self.outbox = outbox
    }

    var paired: PairedBaseInfo? {
        get { lock.withLock { _paired } }
        set { lock.withLock { _paired = newValue } }
    }
    var transfers: [TourTransferInfo] {
        get { lock.withLock { _transfers } }
        set { lock.withLock { _transfers = newValue } }
    }
    var sendResult: Result<SendSummaryInfo, Error> {
        get { lock.withLock { _sendResult } }
        set { lock.withLock { _sendResult = newValue } }
    }
    var pairResult: Result<PairedBaseInfo, Error>? {
        get { lock.withLock { _pairResult } }
        set { lock.withLock { _pairResult = newValue } }
    }
    var refreshChanges: Bool {
        get { lock.withLock { _refreshChanges } }
        set { lock.withLock { _refreshChanges = newValue } }
    }
    var calls: [String] { lock.withLock { _calls } }
    var pairedNames: [String] { lock.withLock { _pairedNames } }
    var sent: [([TourToSendInput], Bool)] { lock.withLock { _sent } }
    func count(_ call: String) -> Int { calls.filter { $0 == call }.count }

    private func note(_ call: String) { lock.withLock { _calls.append(call) } }

    func release() { gate.signal() }

    func pairWithBase(code: String, deviceName: String) throws -> PairedBaseInfo {
        note("pair")
        lock.withLock { _pairedNames.append(deviceName) }
        let info = try (pairResult ?? .success(Self.base)).get()
        paired = info
        return info
    }

    func pairedBase() throws -> PairedBaseInfo? {
        note("pairedBase")
        return paired
    }

    func unpairBase() throws {
        note("unpair")
        paired = nil
    }

    func isPairCode(text: String) -> Bool { text.hasPrefix("zerogrid://pair?") }

    func outboxDir() -> String {
        try? FileManager.default.createDirectory(at: outbox, withIntermediateDirectories: true)
        return outbox.path
    }

    func refreshWaiting() throws -> Bool {
        note("refreshWaiting")
        return refreshChanges
    }

    func tourTransfers() throws -> [TourTransferInfo] {
        note("tourTransfers")
        return transfers
    }

    func sendTours(tours: [TourToSendInput], batch: Bool, observer: SendObserver) throws -> SendSummaryInfo {
        note("send")
        lock.withLock { _sent.append((tours, batch)) }
        observer.onProgress(progress: SendProgressInfo(
            trackId: tours.first?.trackId ?? "", index: 0, total: UInt32(tours.count), phase: "uploading",
            doneBytes: 1, totalBytes: 2))
        whileSending?()
        if hold { gate.wait() }
        return try sendResult.get()
    }

    func pauseSending() { note("pause") }
    func cancelSending() { note("cancel") }

    static let base = PairedBaseInfo(baseId: "base-1", address: "http://192.0.2.1:8765/", pairedAtMs: 1)
}

@MainActor
private final class FakeScreen: ScreenKeeping {
    var isIdleTimerDisabled: Bool
    var seenWhileSending: [Bool] = []
    init(_ disabled: Bool) { isIdleTimerDisabled = disabled }
}

@MainActor
private final class FakeBackground: BackgroundTime {
    var begun = 0
    var ended: [Int] = []
    var expire: (() -> Void)?

    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
        begun += 1
        expire = expired
        return begun
    }

    func endBackgroundTask(_ id: Int) { ended.append(id) }
}

private final class FakeNetwork: LocalNetworkChecking, @unchecked Sendable {
    private let lock = NSLock()
    private var _asked: [String] = []
    let deny: Bool
    init(deny: Bool = false) { self.deny = deny }
    var asked: [String] { lock.withLock { _asked } }

    func denied(_ address: String) async -> Bool {
        lock.withLock { _asked.append(address) }
        return deny
    }
}

private struct Failed: Error {}

@MainActor
final class TransferControllerTests: XCTestCase {
    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    private func controller(
        _ core: FakeTransferCore, screen: FakeScreen? = nil, background: FakeBackground? = nil,
        network: FakeNetwork = FakeNetwork(), zone: TimeZone = .current
    ) -> TransferController {
        TransferController(
            core: core, deviceName: "Stephans iPhone", screen: screen ?? FakeScreen(false),
            background: background ?? FakeBackground(), network: network, timeZone: zone)
    }

    private func track(_ id: String = "01900000-0000-7000-8000-000000000001", started: Int64 = 1_700_000_000_000)
        -> TrackSummary
    {
        TrackSummary(
            id: id, name: nil, activity: "hike", startedMs: started, distanceM: 1000, movingS: 600, ascentM: nil,
            sync: "", takenFrom: nil, counts: true)
    }

    private func paired() -> FakeTransferCore {
        let core = FakeTransferCore()
        core.paired = FakeTransferCore.base
        return core
    }

    private func failure(_ code: String) -> CoreError { CoreError.Failed(code: code, message: "test") }

    private func state(_ id: String, _ status: String = "not_sent", inBatch: Bool = true) -> TourTransferInfo {
        TourTransferInfo(trackId: id, status: status, missing: 0, inBatch: inBatch)
    }

    // MARK: Pairing

    func testPairUsesDeviceName() async {
        let core = FakeTransferCore()
        let transfer = controller(core)
        await transfer.pair("zerogrid://pair?v=1&a=x")
        XCTAssertEqual(core.pairedNames, ["Stephans iPhone"])
        XCTAssertEqual(transfer.base, FakeTransferCore.base)
        XCTAssertNil(transfer.message)
    }

    /// The QR code of the maps is an address, not a pairing: the core is not asked.
    func testMapCodeIsNotAPairCode() async {
        let core = FakeTransferCore()
        let transfer = controller(core)
        XCTAssertFalse(transfer.isPairCode("http://192.168.178.20:8765/"))
        await transfer.pair("http://192.168.178.20:8765/")
        XCTAssertEqual(core.count("pair"), 0)
        XCTAssertEqual(transfer.message, "Das ist kein Kopplungscode von Base.")
        XCTAssertNil(transfer.base)
    }

    func testEveryCodeHasItsText() {
        let texts: [String: String?] = [
            "transfer_unreachable": "Base ist nicht erreichbar. Ist die Freigabe in Base eingeschaltet?",
            "transfer_interrupted": "Verbindung unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen.",
            "paused": "Senden unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen.",
            "transfer_not_paired": "Base kennt dieses iPhone nicht mehr. Kopple es neu.",
            "transfer_wrong_base":
                "Unter dieser Adresse meldet sich nicht deine Base. Scanne den Karten-Code in Base neu.",
            "transfer_base_full": "Base hat nicht genug freien Speicher.",
            "export_no_space": "Nicht genug freier Speicher für das Paket.",
            "transfer_version": "Trail und Base passen nicht zusammen. Aktualisiere beide Apps.",
            "transfer_pair_code": "Das ist kein Kopplungscode von Base.",
            "transfer_pair_expired": "Der Code ist abgelaufen. Erzeuge in Base einen neuen.",
            "transfer_pair_used": "Der Code wurde schon benutzt. Erzeuge in Base einen neuen.",
            "transfer_rejected": "Base konnte die Tour nicht übernehmen.",
            "not_fetched_yet": "Die Tour ist noch nicht ganz auf dem iPhone. „Ansehen“ holt sie.",
            "transfer_internal": "Senden ist fehlgeschlagen.",
            "transfer_busy": "Senden ist fehlgeschlagen.",
            "storage": "Senden ist fehlgeschlagen.",
            "region_io": "Senden ist fehlgeschlagen.",
            "cancelled": nil,
        ]
        for (code, text) in texts {
            XCTAssertEqual(TransferMessages.text(code), text, code)
        }
        XCTAssertEqual(
            TransferMessages.localNetworkDenied,
            "Trail darf nicht auf das lokale Netz zugreifen. Erlaube es in den Einstellungen unter ZeroGrid Trail.")
    }

    /// Only after `transfer_unreachable` is the local network looked at; when it is
    /// refused, that is what the message says.
    func testLocalNetworkCheckedOnlyWhenUnreachable() async {
        let core = paired()
        let network = FakeNetwork(deny: true)
        let transfer = controller(core, network: network)
        await transfer.refreshNow()

        core.sendResult = .failure(failure("transfer_interrupted"))
        await transfer.send(track())
        XCTAssertEqual(network.asked, [])
        XCTAssertEqual(transfer.message, TransferMessages.text("transfer_interrupted"))

        core.sendResult = .success(SendSummaryInfo(
            tours: [SentTourInfo(trackId: track().id, status: "not_sent", missing: 0, error: "transfer_unreachable")],
            stopped: "transfer_unreachable"))
        await transfer.send(track())
        XCTAssertEqual(network.asked, [FakeTransferCore.base.address])
        XCTAssertEqual(transfer.message, TransferMessages.localNetworkDenied)

        let allowed = FakeNetwork(deny: false)
        let other = controller(core, network: allowed)
        await other.refreshNow()
        await other.send(track())
        XCTAssertEqual(allowed.asked.count, 1)
        XCTAssertEqual(other.message, TransferMessages.text("transfer_unreachable"))
    }

    // MARK: Sending

    func testScreenSettingIsRestored() async {
        for before in [true, false] {
            let outcomes: [Result<SendSummaryInfo, Error>] = [
                .success(SendSummaryInfo(tours: [], stopped: nil)),
                .failure(failure("transfer_interrupted")),
                .success(SendSummaryInfo(tours: [], stopped: "cancelled")),
            ]
            for outcome in outcomes {
                let core = paired()
                core.sendResult = outcome
                let screen = FakeScreen(before)
                core.whileSending = { DispatchQueue.main.sync { screen.seenWhileSending.append(screen.isIdleTimerDisabled) } }
                let transfer = controller(core, screen: screen)
                await transfer.refreshNow()
                await transfer.send(track())
                XCTAssertEqual(screen.seenWhileSending, [true], "while sending, before \(before)")
                XCTAssertEqual(screen.isIdleTimerDisabled, before, "after \(outcome), before \(before)")
            }
        }
    }

    func testBackgroundPausesAndEndsTaskOnce() async {
        // The time runs out while sending: paused, ended once, also when sending ends later.
        let core = paired()
        core.hold = true
        let background = FakeBackground()
        let transfer = controller(core, background: background)
        await transfer.refreshNow()
        let sending = Task { await transfer.send(track()) }
        await wait("sending") { transfer.sending }
        transfer.enteredBackground()
        XCTAssertEqual(background.begun, 1)
        background.expire?()
        XCTAssertEqual(core.count("pause"), 1)
        XCTAssertEqual(background.ended, [1])
        background.expire?()
        core.release()
        await sending.value
        XCTAssertEqual(background.ended, [1])
        XCTAssertEqual(core.count("pause"), 1)

        // Sending ends first: ended once, a late expiry does nothing.
        let second = paired()
        second.hold = true
        let time = FakeBackground()
        let other = controller(second, background: time)
        await other.refreshNow()
        let running = Task { await other.send(track()) }
        await wait("sending") { other.sending }
        other.enteredBackground()
        other.enteredBackground()
        XCTAssertEqual(time.begun, 1)
        second.release()
        await running.value
        XCTAssertEqual(time.ended, [1])
        time.expire?()
        XCTAssertEqual(time.ended, [1])
        XCTAssertEqual(second.count("pause"), 0)

        // Not sending: no background time.
        other.enteredBackground()
        XCTAssertEqual(time.begun, 1)
    }

    func testOnlyOneSendAtATime() async {
        let core = paired()
        core.hold = true
        // Without the running send, `sendNew` would send this one.
        core.transfers = [state(track().id)]
        let transfer = controller(core)
        await transfer.refreshNow()
        let first = Task { await transfer.send(track()) }
        await wait("sending") { transfer.sending }
        await transfer.send(track())
        await transfer.sendNew([track()])
        XCTAssertEqual(core.count("send"), 1)
        core.release()
        await first.value
        XCTAssertFalse(transfer.sending)
        XCTAssertNil(transfer.progress)
    }

    func testListOpenedAsksOnlyWhenWaiting() async {
        let core = paired()
        core.transfers = [TourTransferInfo(trackId: "a", status: "sent", missing: 0, inBatch: false)]
        let transfer = controller(core)
        await transfer.refreshNow()
        await transfer.listOpened()
        XCTAssertEqual(core.count("refreshWaiting"), 0)

        core.transfers = [TourTransferInfo(trackId: "a", status: "waiting", missing: 0, inBatch: false)]
        await transfer.refreshNow()
        core.refreshChanges = true
        await transfer.listOpened()
        XCTAssertEqual(core.count("refreshWaiting"), 1)
        // A change is read back.
        core.transfers = [TourTransferInfo(trackId: "a", status: "sent", missing: 0, inBatch: false)]
        await transfer.refreshNow()
        XCTAssertEqual(transfer.states["a"]?.status, "sent")
    }

    func testOutboxIsExcludedFromBackup() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("outbox-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let core = FakeTransferCore(outbox: folder)
        TransferController.excludeOutboxFromBackup(core)
        let values = try folder.resourceValues(forKeys: [.isExcludedFromBackupKey])
        XCTAssertEqual(values.isExcludedFromBackup, true)
    }

    func testSendUsesOffsetAtTourStart() async throws {
        let core = paired()
        let berlin = try XCTUnwrap(TimeZone(identifier: "Europe/Berlin"))
        let transfer = controller(core, zone: berlin)
        await transfer.refreshNow()
        // 2026-07-01 and 2026-01-15, at noon UTC.
        let summer = track("01900000-0000-7000-8000-00000000000a", started: 1_782_907_200_000)
        let winter = track("01900000-0000-7000-8000-00000000000b", started: 1_768_478_400_000)
        core.transfers = [state(summer.id), state(winter.id)]
        await transfer.refreshNow()
        await transfer.send(summer)
        await transfer.sendNew([summer, winter])
        XCTAssertEqual(core.sent.count, 2)
        XCTAssertEqual(core.sent[0].0, [TourToSendInput(trackId: summer.id, utcOffsetMin: 120)])
        XCTAssertFalse(core.sent[0].1)
        XCTAssertEqual(core.sent[1].0, [
            TourToSendInput(trackId: summer.id, utcOffsetMin: 120),
            TourToSendInput(trackId: winter.id, utcOffsetMin: 60),
        ])
        XCTAssertTrue(core.sent[1].1)
    }
    // MARK: List and details (task 10)

    func testBatchCountUsesInBatch() async {
        let core = paired()
        core.transfers = [
            TourTransferInfo(trackId: "a", status: "not_sent", missing: 0, inBatch: true),
            TourTransferInfo(trackId: "b", status: "updates", missing: 0, inBatch: true),
            TourTransferInfo(trackId: "c", status: "waiting", missing: 0, inBatch: false),
            TourTransferInfo(trackId: "d", status: "deleted_in_base", missing: 0, inBatch: false),
            TourTransferInfo(trackId: "e", status: "sent", missing: 0, inBatch: false),
        ]
        let transfer = controller(core)
        XCTAssertEqual(transfer.batchCount, 0)
        await transfer.refreshNow()
        XCTAssertEqual(transfer.batchCount, 2)
    }

    func testSummaryText() {
        func tour(_ status: String, _ error: String? = nil) -> SentTourInfo {
            SentTourInfo(trackId: UUID().uuidString, status: status, missing: 0, error: error)
        }
        let all = SendSummaryInfo(
            tours: [
                tour("sent"), tour("sent"), tour("incomplete"), tour("waiting"), tour("deleted_in_base"),
                tour("not_sent", "gpx"),
            ], stopped: nil)
        XCTAssertEqual(
            TransferMessages.summary(all, reason: nil),
            "2 gesendet · 1 unvollständig · 1 in Base bestätigen · 1 in Base gelöscht · 1 fehlgeschlagen")
        XCTAssertEqual(
            TransferMessages.summary(SendSummaryInfo(tours: [tour("sent")], stopped: nil), reason: nil), "1 gesendet")
        let stopped = SendSummaryInfo(
            tours: [tour("sent"), tour("not_sent", "transfer_unreachable")], stopped: "transfer_unreachable")
        XCTAssertEqual(
            TransferMessages.summary(stopped, reason: TransferMessages.text("transfer_unreachable")),
            "1 gesendet · 1 fehlgeschlagen. Base ist nicht erreichbar. Ist die Freigabe in Base eingeschaltet?")
        XCTAssertEqual(
            TransferMessages.summary(SendSummaryInfo(tours: [], stopped: "paused"), reason: TransferMessages.text("paused")),
            TransferMessages.text("paused"))
    }

    /// The summary of a batch carries the reason; a cancel has none.
    func testBatchEndsWithSummary() async {
        let core = paired()
        core.sendResult = .success(SendSummaryInfo(
            tours: [SentTourInfo(trackId: track().id, status: "sent", missing: 0, error: nil)], stopped: "cancelled"))
        core.transfers = [state(track().id)]
        let transfer = controller(core)
        await transfer.refreshNow()
        await transfer.sendNew([track()])
        XCTAssertEqual(transfer.summaryText, "1 gesendet")
        XCTAssertNil(transfer.message)
    }

    /// Only the tours that count go to the core: 10 sent and 3 new is "3 gesendet", not "13 gesendet".
    func testBatchSendsOnlyToursInBatch() async {
        let core = paired()
        let sent = (0..<10).map { track(String(format: "01900000-0000-7000-8000-0000000001%02d", $0)) }
        let new = (0..<3).map { track(String(format: "01900000-0000-7000-8000-0000000002%02d", $0)) }
        core.transfers = sent.map { state($0.id, "sent", inBatch: false) } + new.map { state($0.id) }
            + [state("01900000-0000-7000-8000-000000000300", "waiting", inBatch: false)]
        let transfer = controller(core)
        await transfer.refreshNow()
        // A track without a state is left out as well.
        let unknown = track("01900000-0000-7000-8000-000000000400")
        await transfer.sendNew(sent + new + [unknown])
        XCTAssertEqual(core.sent.count, 1)
        XCTAssertEqual(core.sent.first?.0.map(\.trackId), new.map(\.id))
        XCTAssertEqual(core.sent.first?.1, true)

        // Nothing that counts: nothing is sent.
        core.transfers = sent.map { state($0.id, "sent", inBatch: false) }
        await transfer.refreshNow()
        await transfer.sendNew(sent)
        XCTAssertEqual(core.count("send"), 1)
        XCTAssertFalse(transfer.sending)
    }

    /// When the batch fails as a whole, the reason stands in the list, where the batch was started.
    func testBatchFailureShowsInList() async {
        for (code, text) in [
            ("export_no_space", "Nicht genug freier Speicher für das Paket."),
            ("storage", "Senden ist fehlgeschlagen."),
        ] {
            let core = paired()
            core.transfers = [state(track().id)]
            core.sendResult = .failure(failure(code))
            let transfer = controller(core)
            await transfer.refreshNow()
            await transfer.sendNew([track()])
            XCTAssertEqual(transfer.summaryText, text, code)
        }
    }

    /// A pairing code that is used or expired means, when sending, that Base does not
    /// know this iPhone (any more): pair anew. When pairing, the texts of the code stay.
    func testPairCodeErrorsWhileSendingAskToPairAgain() async {
        let again = TransferMessages.text("transfer_not_paired")
        for code in ["transfer_pair_expired", "transfer_pair_used"] {
            // Pairing.
            let fresh = FakeTransferCore()
            fresh.pairResult = .failure(failure(code))
            let pairing = controller(fresh)
            await pairing.pair("zerogrid://pair?v=1&a=x")
            XCTAssertEqual(pairing.message, TransferMessages.text(code), code)

            // A single tour: thrown, in `stopped` and as the tour's error.
            let core = paired()
            core.transfers = [state(track().id)]
            let transfer = controller(core)
            await transfer.refreshNow()
            core.sendResult = .failure(failure(code))
            await transfer.send(track())
            XCTAssertEqual(transfer.message, again, "thrown \(code)")
            core.sendResult = .success(SendSummaryInfo(
                tours: [SentTourInfo(trackId: track().id, status: "not_sent", missing: 0, error: code)], stopped: code))
            await transfer.send(track())
            XCTAssertEqual(transfer.message, again, "stopped \(code)")
            core.sendResult = .success(SendSummaryInfo(
                tours: [SentTourInfo(trackId: track().id, status: "not_sent", missing: 0, error: code)], stopped: nil))
            await transfer.send(track())
            XCTAssertEqual(transfer.message, again, "tour error \(code)")

            // The batch: in `stopped` and thrown.
            core.sendResult = .success(SendSummaryInfo(
                tours: [SentTourInfo(trackId: track().id, status: "not_sent", missing: 0, error: code)], stopped: code))
            await transfer.sendNew([track()])
            XCTAssertEqual(transfer.summaryText, "1 fehlgeschlagen. \(again ?? "")", "batch stopped \(code)")
            core.sendResult = .failure(failure(code))
            await transfer.sendNew([track()])
            XCTAssertEqual(transfer.summaryText, again, "batch thrown \(code)")
        }
    }

    func testStatusTexts() {
        func info(_ status: String, missing: UInt32 = 0) -> TourTransferInfo {
            TourTransferInfo(trackId: "a", status: status, missing: missing, inBatch: false)
        }
        XCTAssertEqual(TransferMessages.status(nil), "nicht gesendet")
        XCTAssertEqual(TransferMessages.status(info("not_sent")), "nicht gesendet")
        XCTAssertEqual(TransferMessages.status(info("sent")), "gesendet")
        XCTAssertEqual(TransferMessages.status(info("incomplete", missing: 3)), "Unvollständig gesendet")
        XCTAssertEqual(
            TransferMessages.status(info("incomplete", missing: 3), detail: true),
            "Unvollständig gesendet · 3 Fotos oder Notizen nicht übernommen")
        XCTAssertEqual(
            TransferMessages.status(info("incomplete", missing: 1), detail: true),
            "Unvollständig gesendet · 1 Foto oder Notiz nicht übernommen")
        XCTAssertEqual(TransferMessages.status(info("updates")), "Neues seit dem Senden")
        XCTAssertEqual(TransferMessages.status(info("waiting")), "In Base bestätigen")
        XCTAssertEqual(TransferMessages.status(info("deleted_in_base")), "In Base gelöscht")
    }

    func testProgressOfEmptyPackageIsZero() {
        func progress(_ phase: String, _ done: UInt64, _ total: UInt64) -> SendProgressInfo {
            SendProgressInfo(trackId: "a", index: 1, total: 3, phase: phase, doneBytes: done, totalBytes: total)
        }
        XCTAssertEqual(TransferMessages.percent(progress("uploading", 0, 0)), 0)
        XCTAssertEqual(TransferMessages.percent(progress("uploading", 5, 0)), 0)
        XCTAssertEqual(TransferMessages.percent(progress("uploading", 1, 4)), 25)
        XCTAssertEqual(TransferMessages.progress(progress("uploading", 0, 0), batch: false), "Wird gesendet … 0 %")
        XCTAssertEqual(
            TransferMessages.progress(progress("comparing", 0, 0), batch: true),
            "Tour 2 von 3: Wird mit Base abgeglichen …")
        XCTAssertEqual(TransferMessages.progress(progress("packing", 0, 0), batch: false), "Paket wird gebaut …")
        XCTAssertEqual(TransferMessages.progress(progress("importing", 0, 0), batch: false), "Base importiert …")
    }

    func testSendWithoutPairingOpensScannerAndDoesNotSend() async {
        let core = FakeTransferCore()
        let transfer = controller(core)
        await transfer.refreshNow()
        await transfer.send(track())
        XCTAssertTrue(transfer.wantsPairing)
        XCTAssertEqual(core.count("send"), 0)
        XCTAssertFalse(transfer.sending)
    }
}
