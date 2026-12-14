import Combine
import CoreLocation
import Foundation

/// How long the own live position is sent.
enum LiveDuration: CaseIterable {
    case hour, fourHours, untilOff

    /// nil: until it is stopped.
    var seconds: UInt64? {
        switch self {
        case .hour: return 3600
        case .fourHours: return 4 * 3600
        case .untilOff: return nil
        }
    }
}

/// What the core tells of the own live position: its state, nil once it is no
/// longer sent, and then why, as a word. Neither if an end got through to the server.
struct LiveNews {
    let status: LiveInfo?
    let ended: String
}

/// The calls into the core that `LiveController` uses, replaceable in tests.
/// None runs on the main thread.
struct LiveCalls {
    /// recipients, seconds; waits for the server
    var start: ([String], UInt64?) throws -> Void
    var stop: () throws -> Void
    var status: () throws -> LiveInfo?
    /// It was ended, and the server does not know yet.
    var ending: () -> Bool
    var watch: (Bool) -> Void
    var positions: () throws -> [LivePositionInfo]
}

extension LiveCalls {
    init(core: CoreApp) {
        self.init(
            start: { _ = try core.liveStart(recipients: $0, seconds: $1) },
            stop: { try core.liveStop() },
            status: { try core.liveStatus() },
            ending: { core.liveEnding() },
            watch: { core.liveWatch(on: $0) },
            positions: { try core.livePositions() })
    }
}

/// The own live position and those others send. The core decides when it is
/// reported and when it ends; this shows its state and holds the GPS from the
/// begin of a start, while the app is still in front, until nothing is sent:
/// iOS does not let the GPS start again once the phone is locked.
///
/// What the core tells is only the sign to read its state anew: the reads run
/// one after another on a serial queue, as the stops do, so a later answer is
/// never an older state. An answer read before something newer became known
/// here is dropped (`turn`).
///
/// An end counts here at once, but without a network the others go on seeing the
/// last position. Until the server knows, this holds the time iOS grants in the
/// background, so that the core can go on trying, and tells it (`ending`).
@MainActor
final class LiveController: ObservableObject {
    /// The own live position while it is sent.
    @Published private(set) var status: LiveInfo?
    /// Where those are who send theirs, by name.
    @Published private(set) var people: [LivePositionInfo] = []
    /// Asked for, but the permission or the server has not answered yet.
    @Published private(set) var starting = false
    /// An end or an error to show; the page sets it to nil once shown.
    @Published var message: String?
    /// It was ended, but the server cannot be told: the others still see the last
    /// position. Not for the short moment this takes otherwise.
    @Published private(set) var ending = false
    /// How many starts were taken: the page that asked for one closes with it.
    @Published private(set) var begun = 0
    /// What ages and the time left are counted to. It moves on by itself only while
    /// the app is in front and there is something to count.
    @Published private(set) var now = Date()
    /// Where the others are and how old that is, for the map: with each change, and as time goes.
    var onPeople: (([LivePositionInfo], Date) -> Void)?

    /// One call of `start`.
    private final class Attempt: @unchecked Sendable {
        private let lock = NSLock()
        private var off = false
        /// Nobody wants it any more.
        var calledOff: Bool { lock.withLock { off } }
        func callOff() { lock.withLock { off = true } }
        /// The core's answer came back; only on the main thread.
        var answered = false
    }

    private let calls: LiveCalls
    private let location: LocationService
    /// Everything that does not wait for the server, in the order it is asked for.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.live", qos: .userInitiated)
    /// The starts; apart, so that a stop does not wait behind one.
    private let starts = DispatchQueue(label: "de.zeibig.zerogrid.trail.live-start", qos: .userInitiated)
    /// Changes whenever the state of before no longer counts.
    private var turn = 0
    /// Changes with the account.
    private var account = 0
    /// The start that is wanted and not done yet.
    private var attempt: Attempt?
    /// Starts called off whose call has not returned: what runs meanwhile is
    /// theirs, if anything, and ends with their return.
    private var late = 0
    /// The start that waits for the permission.
    private var waiting: (() -> Void)?
    /// The permission was there when last looked.
    private var permitted: Bool
    private var watches: [AnyCancellable] = []
    /// How often `now` moves on.
    private let ageSeconds: Double
    /// Runs only while `now` is needed.
    private var aging: Task<Void, Never>?
    /// The app is in front.
    private var visible = false
    private let background: BackgroundTime
    /// The core still has to tell the server of an end, as last read.
    private var waits = false
    /// Counts the reads of that: only the newest one counts.
    private var endingReads = 0
    /// After this long an end that waits shows.
    private let endingSeconds: Double
    /// Runs, or has run, while an end waits and nothing is sent.
    private var slow: Task<Void, Never>?
    /// The time in the background, while an end waits.
    private var time: Int?
    /// iOS granted no more of it: not asked for again before the app is in front.
    private var spent = false

    init(
        calls: LiveCalls, location: LocationService, changes: AnyPublisher<LiveNews, Never>,
        positions: AnyPublisher<Void, Never>, background: BackgroundTime, ageSeconds: Double = 10,
        endingSeconds: Double = 3
    ) {
        self.calls = calls
        self.location = location
        self.background = background
        self.ageSeconds = ageSeconds
        self.endingSeconds = endingSeconds
        permitted = location.mayLocate
        watches = [
            changes.sink { [weak self] news in self?.changed(news) },
            positions.sink { [weak self] in self?.readPeople() },
            location.$authorization.dropFirst().sink { [weak self] _ in
                // Published before the value changes; look once it has.
                DispatchQueue.main.async { self?.permissionChanged() }
            },
        ]
        // It may run from before the app was closed.
        read()
        readPeople()
        readEnding()
    }

    convenience init(host: CoreHost, location: LocationService) {
        self.init(
            calls: LiveCalls(core: host.core), location: location, changes: host.liveChanges,
            positions: host.livePositionsChanges, background: SystemBackgroundTime(name: "Live-Standort beenden"))
    }

    // MARK: - Sending

    /// Sends the own position to these contacts; in place of what is sent
    /// already. Nothing begins without the permission for the GPS, which is
    /// asked for if nobody was asked yet. Does nothing while another starts.
    func start(to recipients: [String], lasting duration: LiveDuration) {
        guard !starting, !recipients.isEmpty else { return }
        message = nil
        if refused {
            message = LiveTexts.noPermission
            return
        }
        starting = true
        followEnding()
        if location.mayLocate {
            begin(recipients, duration)
        } else {
            waiting = { [weak self] in self?.begin(recipients, duration) }
            location.askPermission()
        }
    }

    private func begin(_ recipients: [String], _ duration: LiveDuration) {
        let attempt = Attempt()
        self.attempt = attempt
        holdGPS()
        let calls = calls
        let queue = queue
        starts.async {
            // A stop asked for before comes first, or the core would take it for one of this start.
            queue.sync {}
            let result = Result {
                if !attempt.calledOff { try calls.start(recipients, duration.seconds) }
            }
            // The stop may have been faster than the start and ended nothing.
            if attempt.calledOff, case .success = result { try? calls.stop() }
            DispatchQueue.main.async { self.answered(attempt, result) }
        }
    }

    private func answered(_ attempt: Attempt, _ result: Result<Void, Error>) {
        attempt.answered = true
        guard self.attempt === attempt else {
            late -= 1
            turn += 1
            read()
            return
        }
        switch result {
        case .success:
            // It may have ended again already: the core knows. The start is done with that answer.
            turn += 1
            read()
        case .failure(let error):
            finish()
            holdGPS()
            followEnding()
            if let text = LiveTexts.error(error) { message = text }
        }
    }

    private func finish() {
        attempt = nil
        starting = false
    }

    /// Ends it: here and for the GPS at once, at the server as soon as the core
    /// reaches it. Also a start that has no answer yet.
    func stop() {
        callOff()
        turn += 1
        show(nil)
        // Before the phone may be locked; given back once the core says that nothing waits.
        holdTime()
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.stop() }
            DispatchQueue.main.async {
                // It ended all the same; only the messages about it are missing.
                guard account == self.account, case .failure(let error) = result else { return }
                self.message = LiveTexts.error(error)
            }
        }
        readEnding()
    }

    /// "Abbrechen" while one starts: rather nothing is sent. What was sent before it, which
    /// it may have replaced already, ends with it; that was not asked for, so it is said.
    func cancelStart() {
        guard starting else { return }
        let ran = status != nil
        stop()
        if ran { message = LiveTexts.stopped }
    }

    /// No start is wanted any more.
    private func callOff() {
        waiting = nil
        starting = false
        guard let attempt else { return }
        attempt.callOff()
        if !attempt.answered { late += 1 }
        self.attempt = nil
    }

    // MARK: - The positions of others

    /// The map is on screen, or no longer: only meanwhile the core asks where others are.
    func setMapVisible(_ visible: Bool) {
        let calls = calls
        queue.async { calls.watch(visible) }
        self.visible = visible
        age()
        guard visible else { return }
        // Time went on meanwhile, and some may have ended.
        tick()
        readPeople()
        spent = false
        if waits { holdTime() }
        readEnding()
    }

    private func readPeople() {
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.positions() }
            DispatchQueue.main.async {
                guard account == self.account, case .success(let people) = result else { return }
                self.show(people)
            }
        }
    }

    private func show(_ people: [LivePositionInfo]) {
        self.people = people
        tick()
        age()
    }

    // MARK: - An end the server does not know yet

    /// Asks the core whether an end waits, after what was asked of it before; if so, holds
    /// the time in the background. Only such an answer gives it back.
    private func readEnding() {
        endingReads += 1
        let number = endingReads
        let calls = calls
        queue.async {
            let waits = calls.ending()
            DispatchQueue.main.async {
                guard number == self.endingReads else { return }
                self.waits = waits
                if waits { self.holdTime() } else { self.releaseTime() }
                self.followEnding()
            }
        }
    }

    /// Shows an end that waits once that takes long and nothing else is sent or starts.
    private func followEnding() {
        let counts = waits && status == nil && !starting
        guard counts != (slow != nil) else { return }
        slow?.cancel()
        slow = nil
        if ending { ending = false }
        guard counts else { return }
        let step = UInt64(endingSeconds * 1_000_000_000)
        slow = Task { [weak self] in
            try? await Task.sleep(nanoseconds: step)
            guard !Task.isCancelled else { return }
            self?.ending = true
        }
    }

    private func holdTime() {
        guard time == nil, !spent else { return }
        time = background.beginBackgroundTask { [weak self] in
            self?.spent = true
            self?.releaseTime()
        }
        if time == nil { spent = true }
    }

    private func releaseTime() {
        guard let time else { return }
        self.time = nil
        background.endBackgroundTask(time)
    }

    // MARK: - Time

    private func tick() {
        now = Date()
        onPeople?(people, now)
    }

    /// Lets the time go on while something shows it, and no longer.
    private func age() {
        let needed = visible && (status != nil || !people.isEmpty)
        guard needed != (aging != nil) else { return }
        aging?.cancel()
        aging = nil
        guard needed else { return }
        let step = UInt64(ageSeconds * 1_000_000_000)
        aging = Task { [weak self] in
            while true {
                try? await Task.sleep(nanoseconds: step)
                guard !Task.isCancelled, let self else { return }
                self.tick()
            }
        }
    }

    // MARK: - From outside

    /// The account changed: nothing of the previous one shows or holds the GPS,
    /// not even from a call that runs. What the core sends for the account that
    /// is open now shows again.
    func reset() {
        let asked = attempt != nil
        callOff()
        account += 1
        turn += 1
        waits = false
        releaseTime()
        show(nil)
        show([])
        message = nil
        if asked {
            let calls = calls
            queue.async { try? calls.stop() }
        }
        read()
        readPeople()
        readEnding()
    }

    /// News of the core, in the order they happened.
    private func changed(_ news: LiveNews) {
        turn += 1
        // "stopped" may be about what ran before a start, and a stop asked for here let
        // the GPS go already: only the state read below tells whether something is sent.
        // Without a word an end got through to the server, perhaps during a start.
        if news.status == nil && news.ended != "stopped" && !news.ended.isEmpty {
            // Not if it was over for the user before: stopped, or of another account.
            if status != nil, let text = LiveTexts.end(news.ended) { message = text }
            show(nil)
        }
        read()
        readEnding()
    }

    private var refused: Bool {
        location.authorization == .denied || location.authorization == .restricted
    }

    private func permissionChanged() {
        // Also when iOS would ask again ("Einmal erlauben" has run out). Not yet
        // asked again after a restart is no loss.
        let lost = refused || (permitted && !location.mayLocate)
        permitted = location.mayLocate
        if lost {
            guard starting || status != nil else { return }
            stop()
            message = LiveTexts.noPermission
        } else if location.mayLocate, let begin = waiting {
            waiting = nil
            begin()
        }
    }

    // MARK: - The state of the core

    /// Reads what is sent now and shows it. Whatever makes an answer not count
    /// (`turn`, `late`) is followed by another read or by a stop, so a start
    /// answered by the core keeps the GPS until an answer counts.
    private func read() {
        let turn = turn
        let calls = calls
        queue.async {
            let result = Result { try calls.status() }
            DispatchQueue.main.async {
                guard turn == self.turn, self.late == 0 else { return }
                let started = self.attempt?.answered == true
                if started { self.finish() }
                if case .success(let info) = result { self.show(info) } else { self.holdGPS() }
                if started { self.begun += 1 }
            }
        }
    }

    private func show(_ info: LiveInfo?) {
        if info != nil && refused {
            stop()
            message = LiveTexts.noPermission
            return
        }
        if status == nil && info != nil { now = Date() }
        status = info
        holdGPS()
        age()
        followEnding()
    }

    /// The only place that asks for the GPS and lets it go: held while a start
    /// runs or something is sent. A start that waits for the permission has not begun.
    private func holdGPS() {
        let needed = attempt != nil || status != nil
        guard needed != location.isRequired(.live) else { return }
        if needed { location.require(.live) } else { location.release(.live) }
    }
}
