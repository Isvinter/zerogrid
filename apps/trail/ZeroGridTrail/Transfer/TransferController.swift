import Foundation
import os

/// The calls of the core for pairing with Base and sending tours. `CoreApp`
/// has them; the tests bring a stand-in. Everything that uses the network or
/// the disk blocks its thread: never on the main thread.
protocol TransferCore: Sendable {
    func pairWithBase(code: String, deviceName: String) throws -> PairedBaseInfo
    func pairedBase() throws -> PairedBaseInfo?
    func unpairBase() throws
    func isPairCode(text: String) -> Bool
    func outboxDir() -> String
    func refreshWaiting() throws -> Bool
    func tourTransfers() throws -> [TourTransferInfo]
    func sendTours(tours: [TourToSendInput], batch: Bool, observer: SendObserver) throws -> SendSummaryInfo
    func pauseSending()
    func cancelSending()
}

extension CoreApp: TransferCore {}

/// Pairing with Base and sending tours to it: who Base is, what each tour's
/// state is, and the one send that may run.
@MainActor
final class TransferController: ObservableObject {
    /// The paired Base, or nil.
    @Published private(set) var base: PairedBaseInfo?
    /// The state of each tour Base knows of, by track id; empty without pairing.
    @Published private(set) var states: [String: TourTransferInfo] = [:]
    /// The newest progress of the send that runs, at most 10 times a second.
    @Published private(set) var progress: SendProgressInfo?
    @Published private(set) var sending = false
    @Published private(set) var pairing = false
    /// What the last send came to.
    @Published private(set) var summary: SendSummaryInfo?
    /// After "Neue an Base senden": what was sent, and why it stopped early.
    @Published var summaryText: String?
    /// The tour sent alone, while it is sent.
    @Published private(set) var sendingTrack: String?
    /// "Neue an Base senden" runs.
    @Published private(set) var sendingBatch = false
    /// "An Base senden" without pairing: the scanner for the pairing code is to open.
    @Published var wantsPairing = false
    @Published var message: String?

    /// How many tours "Neue an Base senden" would send.
    var batchCount: Int { states.values.filter(\.inBatch).count }

    private let core: TransferCore
    private let deviceName: String
    private let screen: ScreenKeeping
    private let background: BackgroundTime
    private let network: LocalNetworkChecking
    private let timeZone: TimeZone
    /// Only for the UI tests (`-slowSend`): each progress is held that long.
    private let slowProgress: TimeInterval
    private let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "transfer")
    /// Counts the reads of the states; an older answer than the newest is dropped.
    private var reads = 0
    private var askingBase = false
    private var backgroundTask: Int?

    init(
        core: TransferCore, deviceName: String, screen: ScreenKeeping, background: BackgroundTime,
        network: LocalNetworkChecking, timeZone: TimeZone = .current, slowProgress: TimeInterval = 0
    ) {
        self.slowProgress = slowProgress
        self.core = core
        self.deviceName = deviceName
        self.screen = screen
        self.background = background
        self.network = network
        self.timeZone = timeZone
    }

    /// Only the shape of the code Base shows for pairing; the address of the maps is none.
    nonisolated func isPairCode(_ text: String) -> Bool { core.isPairCode(text: text) }

    /// At every start: the packages waiting to be sent can be built again; they stay out of the backup.
    nonisolated static func excludeOutboxFromBackup(_ core: TransferCore) {
        var folder = URL(fileURLWithPath: core.outboxDir(), isDirectory: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
    }

    // MARK: Pairing

    /// Pairs with the Base whose code was scanned. Can take minutes when Base answers slowly.
    func pair(_ code: String) async {
        guard !pairing, !sending else { return }
        guard core.isPairCode(text: code) else {
            message = TransferMessages.text("transfer_pair_code")
            return
        }
        pairing = true
        defer { pairing = false }
        message = nil
        let core = core
        let name = deviceName
        let result = await Task.detached(priority: .userInitiated) {
            Result { try core.pairWithBase(code: code, deviceName: name) }
        }.value
        switch result {
        case .success(let info):
            base = info
            await refreshNow()
        case .failure(let error):
            log.error("pairing failed: \(describe(error), privacy: .public)")
            await show(TransferMessages.code(error), address: Self.address(inPairCode: code), sending: false)
        }
    }

    /// "Verbindung aufheben": ends the pairing, the address of the maps stays; not while sending.
    func unpair() {
        guard !sending, !pairing else { return }
        let core = core
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try core.unpairBase() } }.value
            switch result {
            case .success:
                base = nil
                states = [:]
                summary = nil
            case .failure(let error):
                log.error("unpairing failed: \(describe(error), privacy: .public)")
                message = TransferMessages.failed
            }
            await refreshNow()
        }
    }

    // MARK: States

    /// Reads the pairing and the states again, off the main thread.
    func refresh() {
        Task { await refreshNow() }
    }

    func refreshNow() async {
        reads += 1
        let read = reads
        let core = core
        let result = await Task.detached(priority: .userInitiated) {
            Result { (try core.pairedBase(), try core.tourTransfers()) }
        }.value
        guard read == reads else { return }
        switch result {
        case .success(let (base, transfers)):
            self.base = base
            states = Dictionary(transfers.map { ($0.trackId, $0) }, uniquingKeysWith: { _, last in last })
        case .failure(let error):
            log.error("reading the transfers failed: \(describe(error), privacy: .public)")
        }
    }

    /// The list of tours was opened: Base is asked about the tours that wait for
    /// an answer there, and only then. One at a time; a second call meanwhile does nothing.
    func listOpened() async {
        guard !askingBase, !sending, !pairing, base != nil,
              states.values.contains(where: { $0.status == "waiting" })
        else { return }
        askingBase = true
        defer { askingBase = false }
        let core = core
        let result = await Task.detached(priority: .utility) { Result { try core.refreshWaiting() } }.value
        switch result {
        case .success(true):
            await refreshNow()
        case .success(false):
            break
        case .failure(let error):
            log.error("asking Base failed: \(describe(error), privacy: .public)")
        }
    }

    // MARK: Sending

    /// "An Base senden" for one tour; without pairing, the scanner opens instead
    /// and the tour is sent with the next tap.
    func send(_ track: TrackSummary) async {
        guard base != nil else {
            if !sending, !pairing { wantsPairing = true }
            return
        }
        await run([track], batch: false)
    }

    /// The text of what the send that runs is doing.
    var progressText: String? {
        progress.map { TransferMessages.progress($0, batch: sendingBatch) }
    }

    /// "Neue an Base senden": only those of `tracks` that count (`inBatch`) go to
    /// the core. It would leave the others as they are, but name them in its summary.
    func sendNew(_ tracks: [TrackSummary]) async {
        await run(tracks.filter { states[$0.id]?.inBatch == true }, batch: true)
    }

    /// "Abbrechen" while sending.
    func cancel() {
        core.cancelSending()
    }

    /// The app went to the background: the send that runs gets the time iOS grants.
    /// When it runs out, the send pauses; the next "Senden" continues it.
    func enteredBackground() {
        guard sending, backgroundTask == nil else { return }
        backgroundTask = background.beginBackgroundTask { [weak self] in
            guard let self, self.backgroundTask != nil else { return }
            self.core.pauseSending()
            self.endBackground()
        }
    }

    private func endBackground() {
        guard let task = backgroundTask else { return }
        backgroundTask = nil
        background.endBackgroundTask(task)
    }

    private func run(_ tracks: [TrackSummary], batch: Bool) async {
        guard !sending, !pairing, base != nil, !tracks.isEmpty else { return }
        sending = true
        sendingBatch = batch
        sendingTrack = batch ? nil : tracks.first?.id
        message = nil
        summary = nil
        summaryText = nil
        let screenWasKept = screen.isIdleTimerDisabled
        screen.isIdleTimerDisabled = true
        let tours = tracks.map {
            TourToSendInput(trackId: $0.id, utcOffsetMin: TracksController.utcOffsetMin($0, in: timeZone))
        }
        let relay = ProgressRelay(hold: slowProgress) { [weak self] progress in self?.progress = progress }
        let core = core
        let result = await Task.detached(priority: .userInitiated) {
            Result { try core.sendTours(tours: tours, batch: batch, observer: relay) }
        }.value
        relay.close()
        progress = nil
        screen.isIdleTimerDisabled = screenWasKept
        sending = false
        sendingBatch = false
        sendingTrack = nil
        endBackground()

        switch result {
        case .success(let done) where batch:
            summary = done
            var reason: String?
            if let stopped = done.stopped { reason = await text(stopped, address: base?.address, sending: true) }
            summaryText = TransferMessages.summary(done, reason: reason)
        case .success(let done):
            summary = done
            if let code = done.stopped ?? done.tours.first?.error {
                await show(code, address: base?.address, sending: true)
            }
        case .failure(let error):
            log.error("sending failed: \(describe(error), privacy: .public)")
            await show(TransferMessages.code(error), address: base?.address, sending: true)
            // The batch was started from the list: its reason stands there as well.
            if batch { summaryText = message }
        }
        // Tours may have been sent even when the call failed.
        await refreshNow()
    }

    /// The text for `code`; after `transfer_unreachable`, first whether iOS keeps Trail off the network.
    private func show(_ code: String, address: String?, sending: Bool) async {
        message = await text(code, address: address, sending: sending)
    }

    private func text(_ code: String, address: String?, sending: Bool) async -> String? {
        if code == "transfer_unreachable", let address, await network.denied(address) {
            return TransferMessages.localNetworkDenied
        }
        // When sending, a used or expired code means that Base does not know this iPhone: pair anew.
        if sending, ["transfer_pair_expired", "transfer_pair_used"].contains(code) {
            return TransferMessages.text("transfer_not_paired")
        }
        return TransferMessages.text(code)
    }

    /// The address of Base inside a pairing code (`a=`), for the check of the local network.
    nonisolated static func address(inPairCode code: String) -> String? {
        URLComponents(string: code)?.queryItems?.first { $0.name == "a" }?.value
    }
}

/// Hands the progress of the core to the main thread, at most every 100 ms;
/// the newest state always arrives, and nothing after `close()`.
private final class ProgressRelay: SendObserver, @unchecked Sendable {
    private let lock = NSLock()
    private let deliver: @MainActor (SendProgressInfo) -> Void
    private var latest: SendProgressInfo?
    private var scheduled = false
    private var closed = false
    private var last = DispatchTime(uptimeNanoseconds: 0)
    private let hold: TimeInterval
    private static let gap: UInt64 = 100_000_000

    init(hold: TimeInterval = 0, deliver: @escaping @MainActor (SendProgressInfo) -> Void) {
        self.hold = hold
        self.deliver = deliver
    }

    func onProgress(progress: SendProgressInfo) {
        defer { if hold > 0 { Thread.sleep(forTimeInterval: hold) } }
        let wait: UInt64? = lock.withLock {
            latest = progress
            guard !scheduled, !closed else { return nil }
            scheduled = true
            let since = DispatchTime.now().uptimeNanoseconds &- last.uptimeNanoseconds
            return since >= Self.gap ? 0 : Self.gap - since
        }
        guard let wait else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + .nanoseconds(Int(wait))) { [self] in
            let next: SendProgressInfo? = lock.withLock {
                scheduled = false
                last = .now()
                return closed ? nil : latest
            }
            guard let next else { return }
            MainActor.assumeIsolated { deliver(next) }
        }
    }

    /// Called on the main thread once the send returned.
    func close() {
        lock.withLock { closed = true }
    }
}
