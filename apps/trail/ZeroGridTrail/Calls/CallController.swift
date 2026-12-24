import Combine
import Foundation

/// The call as Trail shows it. One that only rings is not among them while the system shows it.
struct CallShown: Equatable {
    /// Trail's own, the same for the whole call.
    let id: UUID
    let peer: String
    let name: String
    /// The user called; also if the call of the other one took the place of the own.
    let outgoing: Bool
    var phase: CallPhaseInfo
    /// When the call was accepted.
    var talkingSince: Date?
}

/// Leads a call between the core, the system (CallKit) and the sound. The core decides the course
/// of a call; the system decides when it may begin, be answered or end, as it can do that without
/// Trail being on screen. So a button here only asks the system, and what the system confirms goes
/// to the core.
///
/// A call has Trail's own id, the one by which the system knows it from the first moment, and the
/// core's, which comes later and may change when both called each other. The system's is a new one
/// if the call is shown again after the system has ended or refused it. What the core tells comes
/// in its order on the main thread, but the id that `start` returns may come before or after it.
///
/// After a push the system has to show a call at once, before the core knows of one. It waits as
/// `waiting`, never beside a `current` one, and becomes that once the core tells whose it is.
///
/// Every method of the system may call back before it returns, so the state here is always changed
/// before one is called.
@MainActor
final class CallController: ObservableObject, CallSystemDelegate {
    /// Stays a moment after the end, for the reason.
    @Published private(set) var shown: CallShown?
    /// The server of the account connects calls.
    @Published private(set) var supported = false
    @Published private(set) var muted = false
    /// The page of the call is open; the user may put it away.
    @Published var pageOpen = false
    /// The page was put away while there is a call: the bar leads back to it.
    var minimized: Bool { shown != nil && !pageOpen }
    /// Why no call began; the page sets it to nil once shown.
    @Published var message: String?
    /// No call begins for want of the microphone, or the other one hears nothing.
    @Published var microphoneMissing = false
    /// A call needs the audio of the phone from now on, or no longer: told before the system or
    /// the core hears of the call. One that only rings needs none.
    var onRuns: ((Bool) -> Void)?
    /// The own call rings at the other one and the audio is there: time for the ringback tone.
    var onRinging: ((Bool) -> Void)?
    /// The server has said itself whether it connects calls, also if nothing changes; false too if
    /// nobody is signed in. What was known before is not told, nor any other error.
    var onSupport: ((Bool) -> Void)?
    /// The phone has another network, or one again.
    var onNetwork: (() -> Void)?
    /// The core has told whose call the system shows because of a push.
    var onCallerKnown: (() -> Void)?

    private final class Call {
        /// How far the system is with showing that it rings.
        enum Showing {
            /// An own call.
            case never
            /// It has not answered: it may not know the call yet.
            case asked
            case shown
            /// It does not ring here (any more), but the core still has the call: the user may
            /// yet take it with the button, and it rings on at the other devices.
            case silent
        }

        let id: UUID
        /// The one the system knows. It may refuse one that is over, so that is never used again.
        var systemId: UUID
        let peer: String
        let name: String
        let outgoing: Bool
        /// The system shows it for a push without its name, until the core tells whose it is.
        var nameless: Bool
        /// A push came while it rang here. That may have been for another call, which the core does
        /// not look for as long as it has this one.
        var pushed = false
        /// The core's id.
        var core: String?
        /// The core has told of the call by the id in `core`. Until then, news with another id are
        /// of an earlier call; from then on, they mean that the id changed. A push for a call that
        /// rang in silence sets it back, as the core may have lost that call meanwhile.
        var told = false
        /// The start that has not brought an id yet.
        var attempt: Attempt?
        /// The system has begun the own call.
        var started = false
        var phase: CallPhaseInfo
        /// The core waits for an answer.
        var rings = false
        /// It is an own call, or was answered here.
        var runs = false
        var connected = false
        var showing: Showing
        /// The button was pressed before the system knew the call.
        var wanted = false

        init(peer: String, name: String, outgoing: Bool, wokenAs id: UUID? = nil) {
            self.id = id ?? UUID()
            systemId = self.id
            nameless = id != nil
            self.peer = peer
            self.name = name
            self.outgoing = outgoing
            phase = outgoing ? .calling : .incoming
            showing = outgoing ? .never : .asked
        }
    }

    /// A call that the system was asked to show because of a push, until the core tells of it.
    private final class Woken {
        /// A new one once the system has refused it.
        var id: UUID
        /// Whether the system shows it; nil as long as it has not said so.
        var shows: Bool?
        /// The user has answered it: that waits for the core.
        var answered = false
        /// The user has ended it, also after answering: the core still has to hear of that.
        var declined = false
        /// The core stayed silent.
        var limit: Task<Void, Never>?

        init(_ id: UUID, shows: Bool? = nil) {
            self.id = id
            self.shows = shows
        }
    }

    /// One `start` of the core. Its id may be known first on the queue that called or on the main
    /// thread, and the call may be given up meanwhile: whoever comes second hangs up, once.
    private final class Attempt: @unchecked Sendable {
        private let lock = NSLock()
        private var id: String?
        private var off = false

        /// Only on the main thread, as `told`.
        let call: Call
        /// The core has told of the call before `start` returned.
        var told = false

        init(_ call: Call) { self.call = call }

        var calledOff: Bool { lock.withLock { off } }
        /// True if the call is to be hung up, as nobody wants it any more.
        func learn(_ id: String) -> Bool {
            lock.withLock {
                guard self.id == nil else { return false }
                self.id = id
                return off
            }
        }
        /// The id, if it is known and so the call is to be hung up.
        func callOff() -> String? {
            lock.withLock {
                off = true
                return id
            }
        }
    }

    /// Time in the background that iOS granted. It is given back once, whoever asks for it first.
    @MainActor
    final class HeldTime {
        private let background: BackgroundTime
        private var id: Int?

        /// nil if iOS grants none.
        init?(_ background: BackgroundTime, expired: @escaping @MainActor (HeldTime) -> Void) {
            self.background = background
            id = background.beginBackgroundTask { [weak self] in
                if let self { expired(self) }
            }
            if id == nil { return nil }
        }

        func giveBack() {
            guard let id else { return }
            self.id = nil
            background.endBackgroundTask(id)
        }

        func giveBack(after seconds: Double) {
            Task {
                try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
                giveBack()
            }
        }
    }

    private let calls: CallCalls
    private let system: CallSystem
    private let sound: CallSound
    private let network: CallNetworkWatching
    private let permissions: PermissionAsking
    private let background: BackgroundTime
    /// How long the reason of an end is shown.
    private let endSeconds: Double
    /// How long the core has for telling the server of an end: it only queues it.
    private let tellSeconds: Double
    /// The same when iOS grants no more time: it ends an app that does not give it back soon.
    private let expiredSeconds: Double
    /// How long the core has for telling of a call after a push; its own limit is 8 s.
    private let wokenSeconds: Double
    /// The starts, one after the other: news of a new id belong to the oldest open attempt.
    private let starts = DispatchQueue(label: "de.zeibig.zerogrid.trail.call-start", qos: .userInitiated)
    /// Whether the server connects calls; apart, as it waits for the server.
    private let support = DispatchQueue(label: "de.zeibig.zerogrid.trail.call-support", qos: .userInitiated)
    /// The server is being asked for this account, and was to be asked once more meanwhile.
    private var supportAsked = false
    private var supportAgain = false
    /// It has answered since the start or the last change of the account.
    private var supportAnswered = false
    private var watch: AnyCancellable?

    /// The call that rings or runs here.
    private var current: Call?
    /// The call of a push that the core has not told of.
    private var waiting: Woken?
    /// The ends of calls for a system that does not know them yet, by Trail's ids.
    private var ends: [UUID: CallSystemEnd] = [:]
    /// Somebody else calls while the own call has no answer of the core yet. It rings once that
    /// is over: the core takes only one call.
    private var later: CallInfo?
    /// Starts whose id has not come on the main thread, the oldest first.
    private var attempts: [Attempt] = []
    /// Core ids of calls that are over here, the oldest first. News of them may still be on the way.
    private var over: [String] = []
    /// Changes with the account.
    private var account = 0
    /// The user is asked for the microphone, for an own call.
    private var asking = false
    private var inFront = false
    private var audioActive = false
    private var toneOn = false
    /// The time in the background, from the first moment until a sound keeps Trail awake: the
    /// ringback tone or the voice. The active audio alone does not.
    private var time: HeldTime?
    /// The conversation in which the button was pressed last, as long as it is on screen.
    private var pressedFor: String?
    /// The time in the background for the question whether another call rings.
    private var search: HeldTime?
    /// Takes the reason away.
    private var closing: Task<Void, Never>?

    init(
        calls: CallCalls, system: CallSystem, sound: CallSound, network: CallNetworkWatching,
        permissions: PermissionAsking, background: BackgroundTime, news: AnyPublisher<CallNews, Never>,
        endSeconds: Double = 2, tellSeconds: Double = 2, expiredSeconds: Double = 0.5,
        wokenSeconds: Double = 10
    ) {
        self.calls = calls
        self.system = system
        self.sound = sound
        self.network = network
        self.permissions = permissions
        self.background = background
        self.endSeconds = endSeconds
        self.tellSeconds = tellSeconds
        self.expiredSeconds = expiredSeconds
        self.wokenSeconds = wokenSeconds
        system.delegate = self
        sound.onEvent = { call, event in calls.media(call, event) }
        network.onChange = { [weak self] in
            calls.networkChanged()
            self?.networkChanged()
        }
        watch = news.sink { [weak self] news in
            switch news {
            case .call(let call): self?.told(call)
            case .media(let call, let order): self?.ordered(call, order)
            case .nothingRings: self?.nothingRings()
            }
        }
    }

    // MARK: - The buttons

    /// Calls this contact, or takes the call of theirs that rings.
    func call(peer: String, name: String) {
        pressedFor = peer
        guard !asking, mayBegin(peer) else { return }
        message = nil
        microphoneMissing = false
        switch permissions.state(.microphone) {
        case .allowed:
            begin(Call(peer: peer, name: name, outgoing: true))
        case .denied:
            microphoneMissing = true
        case .undetermined:
            asking = true
            let account = account
            Task {
                let allowed = await permissions.request(.microphone)
                guard account == self.account else { return }
                asking = false
                if !allowed {
                    if pressedFor == peer { microphoneMissing = true }
                } else if mayBegin(peer) {
                    // Much may have happened meanwhile.
                    begin(Call(peer: peer, name: name, outgoing: true))
                }
            }
        }
    }

    /// Whether an own call can begin; otherwise does what the button means instead.
    private func mayBegin(_ peer: String) -> Bool {
        if let current {
            if current.peer != peer {
                message = CallTexts.running
            } else if current.rings && !current.outgoing {
                message = nil
                take(current)
            } else {
                pageOpen = true
            }
            return false
        }
        // It may be the call of this contact: the button takes it as soon as that is known.
        if waiting != nil {
            message = CallTexts.running
            return false
        }
        if !network.connected { message = CallTexts.noNetwork }
        return network.connected
    }

    /// The conversation is no longer on screen. Why no call began was for it: nothing of that
    /// shows in another one, also if it turns out only later.
    func leftConversation(with peer: String) {
        if pressedFor == peer { pressedFor = nil }
        if message != nil { message = nil }
        // During a call its own page says so.
        if shown == nil, microphoneMissing { microphoneMissing = false }
    }

    func answer() {
        if let current, current.rings, !current.outgoing { take(current) }
    }

    func decline() { hangup() }

    func hangup() {
        guard let current else { return clearShown() }
        // Nobody sees a call the system does not show.
        guard current.showing == .never || current.showing == .shown else { return }
        system.end(current.systemId)
    }

    func toggleMute() {
        guard let current, current.runs else { return }
        let on = !muted
        // Not left to the system: who mutes must not be heard, whatever becomes of the wish.
        mute(on)
        system.setMuted(current.systemId, on)
    }

    private func mute(_ on: Bool) {
        guard muted != on else { return }
        muted = on
        sound.setMuted(on)
    }

    /// Answers the call of somebody else, as far as the system is with it.
    private func take(_ call: Call) {
        switch call.showing {
        case .asked:
            call.wanted = true
        case .silent:
            // The system does not know this call, so for it an own one begins.
            let own = Call(peer: call.peer, name: call.name, outgoing: true)
            own.core = call.core
            own.told = true
            own.rings = true
            own.pushed = call.pushed
            begin(own)
        case .shown, .never:
            system.answer(call.systemId)
        }
    }

    // MARK: - An own call

    private func begin(_ call: Call) {
        clearShown()
        current = call
        call.runs = true
        show(call)
        holdTime()
        onRuns?(true)
        system.start(call.systemId, name: call.name)
    }

    func systemStarted(_ id: UUID) {
        guard let call = current, call.systemId == id, !call.started else { return }
        call.started = true
        // The other one may have called meanwhile.
        if call.rings { accept(call) } else { start(call) }
    }

    private func start(_ call: Call) {
        let attempt = Attempt(call)
        call.attempt = attempt
        attempts.append(attempt)
        let calls = calls
        let peer = call.peer
        starts.async {
            guard !attempt.calledOff else {
                DispatchQueue.main.async { self.answered(attempt, nil) }
                return
            }
            let result = Result { try calls.start(peer) }
            // Here, before the next start: the core takes only one call.
            if case .success(let id) = result, attempt.learn(id) { calls.hangup(id) }
            DispatchQueue.main.async { self.answered(attempt, result) }
        }
    }

    /// `start` returned; nil if it was not called any more.
    private func answered(_ attempt: Attempt, _ result: Result<String, Error>?) {
        attempts.removeAll { $0 === attempt }
        let call = attempt.call
        switch result {
        case nil: break
        case .success(let id):
            // Otherwise the news have brought it, and may have changed it since.
            guard !attempt.told else { return }
            guard call.attempt === attempt else { return forget(id) }
            call.attempt = nil
            // The call of the other one, taken meanwhile, was over before this one began.
            if let before = call.core { forget(before) }
            call.core = id
            call.told = false
        case .failure(let error):
            guard call.attempt === attempt else { return }
            call.attempt = nil
            // Refused because the call of the other one was taken instead.
            guard call.core == nil else { return }
            if pressedFor == call.peer { message = CallTexts.startError(error) }
            finish(call, tells: .failed)
        }
    }

    /// The core tells of an own call whose id has not come yet.
    private func learn(_ id: String) {
        guard current?.core != id, !over.contains(id), let attempt = attempts.first(where: { !$0.told })
        else { return }
        attempt.told = true
        if attempt.learn(id) { calls.hangup(id) }
        guard attempt.call.attempt === attempt else { return forget(id) }
        attempt.call.attempt = nil
        if let before = attempt.call.core { forget(before) }
        attempt.call.core = id
    }

    // MARK: - News of the core

    /// The call began or changed, in the order in which it happened.
    func told(_ info: CallInfo) {
        if info.outgoing { learn(info.call) }
        guard !over.contains(info.call) else { return }
        defer { if info.phase == .incoming { endSearch() } }
        if info.call == later?.call {
            if case .over = info.phase { later = nil }
            return
        }
        guard let call = current else {
            guard info.phase == .incoming else { return }
            if let woken = waiting { join(woken, info) } else { ring(info) }
            return
        }
        if call.core != info.call {
            // Both called each other: the call of the other one takes the place of the own.
            let replaces = call.told || (call.core == nil && info.phase == .incoming)
            guard call.outgoing, call.peer == info.peer, replaces else {
                if info.phase == .incoming { later = info }
                return
            }
            if let before = call.core { forget(before) }
            call.core = info.call
        }
        call.told = true
        changed(call, info)
        if current === call { rename(call) }
    }

    private func changed(_ call: Call, _ info: CallInfo) {
        switch info.phase {
        case .incoming:
            // Told again, or the other one was faster than the own call: then it is answered.
            guard call.outgoing, !call.rings, call.phase == .calling || call.phase == .ringing else { return }
            call.rings = true
            if call.started { accept(call) }
        case .over(let reason):
            // Before the time of this call is given back.
            if call.pushed { beginSearch() }
            finish(call, tells: Self.systemEnd(reason), reason: reason)
            // Once for a push, as the next call has seen none.
            if call.pushed { calls.woken() }
        default:
            if info.phase == .connecting { taken(call) }
            call.phase = info.phase
            // From now on the voice keeps Trail awake.
            if call.phase == .talking {
                releaseTime()
                // So the push was for this call.
                call.pushed = false
            }
            if shown?.id == call.id {
                shown?.phase = info.phase
                shown?.talkingSince = info.talkingMs.map { Date(timeIntervalSinceNow: -Double($0) / 1000) }
            }
            tellTone()
            if call.outgoing { tellSystem(call) }
        }
    }

    private func tellSystem(_ call: Call) {
        if call.phase == .connecting {
            system.connecting(call.systemId)
        } else if call.phase == .talking, !call.connected {
            call.connected = true
            system.connected(call.systemId)
        }
    }

    private static func systemEnd(_ reason: String) -> CallSystemEnd {
        switch reason {
        case "no_answer": return .unanswered
        case "elsewhere": return .elsewhere
        case "failed", "unavailable", "no_server", "signed_out": return .failed
        default: return .remote
        }
    }

    func ordered(_ call: String, _ order: CallMediaOrder) {
        // What the core ordered before it heard of an end here comes too late.
        guard current?.core == call else { return }
        sound.perform(order, call: call)
    }

    // MARK: - Being called

    private func ring(_ info: CallInfo) {
        let call = Call(peer: info.peer, name: info.name, outgoing: false)
        call.core = info.call
        call.told = true
        call.rings = true
        clearShown()
        current = call
        holdTime()
        Task {
            // It may be over already.
            guard current === call, call.showing == .asked else { return }
            let id = call.systemId
            rang(id, await system.ring(id, name: call.name))
        }
    }

    /// The system shows the call, or does not let it ring ("Nicht stören").
    private func rang(_ id: UUID, _ shows: Bool) {
        if let woken = waiting, woken.id == id {
            if woken.shows == nil { woken.shows = shows }
            return
        }
        let call = current?.systemId == id ? current : nil
        // After a push for a call that rings the system answers twice.
        let first = call?.showing == .asked
        if first { call?.showing = shows ? .shown : .silent }
        if let end = ends.removeValue(forKey: id) {
            if shows { system.ended(id, end) }
            return
        }
        // Answered or ended by the system already.
        guard let call, first, call.rings else { return }
        if !shows {
            // Not declined: that would end it for all devices of the account.
            hush(call)
        } else {
            if !system.showsIncoming { show(call) }
            rename(call)
        }
        if call.wanted, current === call { take(call) }
    }

    /// The call rings here no longer, but goes on for the core.
    private func hush(_ call: Call) {
        call.showing = .silent
        clearShown()
        releaseTime()
    }

    func systemAnswered(_ id: UUID) {
        if let woken = waiting, woken.id == id {
            guard !woken.answered, !woken.declined, woken.shows != false else { return }
            woken.answered = true
            woken.shows = true
            // The system takes the audio at once.
            onRuns?(true)
            return
        }
        // Not one that has ended meanwhile, or whose ringing has.
        guard let call = current, call.systemId == id, call.rings, !call.outgoing, call.showing != .silent
        else { return }
        call.runs = true
        onRuns?(true)
        takenHere(call)
    }

    private func takenHere(_ call: Call) {
        // Who answers knows the call, whatever becomes of `ring`.
        call.showing = .shown
        // Also if the phone is locked: the page shows when Trail comes to the front.
        show(call)
        accept(call)
        rename(call)
    }

    /// Gives a nameless call its name, once the core has told it and the system knows the call.
    private func rename(_ call: Call) {
        guard call.nameless, call.told, call.showing == .shown else { return }
        call.nameless = false
        system.rename(call.systemId, name: call.name)
    }

    private func accept(_ call: Call) {
        guard let core = call.core else { return }
        call.rings = false
        taken(call)
        call.phase = .connecting
        shown?.phase = .connecting
        // The own call may have rung at the other one.
        tellTone()
        calls.answer(core)
        checkMicrophone()
    }

    // MARK: - Woken by a push

    /// Apple woke Trail: a call is shown before this returns.
    func woken() {
        if let call = current {
            // The core knows of one call only, and that is another one.
            guard call.rings, !call.outgoing else { return turnAway() }
            holdTime()
            call.pushed = true
            if call.showing == .silent {
                // Now the system may let it ring. It may be over long since, as iOS halts Trail
                // meanwhile, and the push for another one: so without the name.
                call.showing = .asked
                call.nameless = true
                call.told = false
                // Only if the end still waits for the system is it not over there: then it goes on.
                if ends.removeValue(forKey: call.systemId) == nil { call.systemId = UUID() }
            }
            ringNow(call.systemId, name: call.nameless ? CallTexts.unknown : call.name)
        } else if let woken = waiting {
            // The core begins to wait anew, and so does Trail.
            wait(for: woken)
            if woken.declined {
                turnAway()
            } else {
                if woken.shows == false {
                    woken.id = UUID()
                    woken.shows = nil
                }
                ringNow(woken.id, name: CallTexts.unknown)
            }
        } else {
            let woken = Woken(UUID())
            wait(for: woken)
            ringNow(woken.id, name: CallTexts.unknown)
        }
        calls.woken()
    }

    /// Apple woke Trail before there was a controller: the system was asked to show `id` already.
    /// `shows` as `ringNow` told it, nil if it has not yet; then `wokenShows` follows. What the user
    /// did meanwhile follows as `systemAnswered` or `systemEnded`.
    func woken(shown id: UUID, shows: Bool?) {
        if current == nil, waiting == nil {
            wait(for: Woken(id, shows: shows))
        } else {
            // One too many: there is a call already.
            if let call = current, call.rings, !call.outgoing { call.pushed = true }
            if shows == nil { ends[id] = .failed }
            if shows == true { system.ended(id, .failed) }
        }
        calls.woken()
    }

    func wokenShows(_ id: UUID, _ shows: Bool) { rang(id, shows) }

    private func ringNow(_ id: UUID, name: String) {
        system.ringNow(id, name: name) { [weak self] in self?.rang(id, $0) }
    }

    /// Every push has to show a call, also one that cannot be taken: it is over at once.
    private func turnAway() {
        let id = UUID()
        let system = system
        system.ringNow(id, name: CallTexts.unknown) { if $0 { system.ended(id, .failed) } }
    }

    private func wait(for woken: Woken) {
        waiting = woken
        holdTime()
        woken.limit?.cancel()
        let nanoseconds = UInt64(wokenSeconds * 1_000_000_000)
        woken.limit = Task { [weak self] in
            try? await Task.sleep(nanoseconds: nanoseconds)
            guard !Task.isCancelled else { return }
            self?.dropWoken(.remote)
        }
    }

    /// The core tells whose call the system shows. It knows one that rings, so it is this one.
    private func join(_ woken: Woken, _ info: CallInfo) {
        waiting = nil
        woken.limit?.cancel()
        if woken.declined {
            forget(info.call)
            calls.decline(info.call)
            // Not held any more if it ran out meanwhile.
            holdTime()
            return releaseTime(after: tellSeconds)
        }
        let call = Call(peer: info.peer, name: info.name, outgoing: false, wokenAs: woken.id)
        call.core = info.call
        call.told = true
        call.rings = true
        call.runs = woken.answered
        clearShown()
        current = call
        onCallerKnown?()
        if woken.answered {
            takenHere(call)
        } else if let shows = woken.shows {
            rang(call.systemId, shows)
        }
    }

    private func nothingRings() {
        endSearch()
        dropWoken(.remote)
    }

    /// The core is asked for another call. The answer ends the search, or its limit.
    private func beginSearch() {
        endSearch()
        search = HeldTime(background) { $0.giveBack() }
        search?.giveBack(after: wokenSeconds)
    }

    private func endSearch() {
        search?.giveBack()
        search = nil
    }

    /// The call of a push is over before the core has told of one. `seconds`: how long Trail stays
    /// awake for an end that the system cannot hear yet.
    private func dropWoken(_ end: CallSystemEnd, within seconds: Double? = nil) {
        guard let woken = waiting else { return }
        waiting = nil
        woken.limit?.cancel()
        letGo(woken)
        if woken.declined {
            // After a second push the system may be about to show it once more.
            releaseTime(after: seconds ?? tellSeconds)
        } else if let shows = woken.shows {
            if shows { system.ended(woken.id, end) }
            releaseTime()
        } else {
            ends[woken.id] = end
            releaseTime(after: seconds ?? tellSeconds)
        }
    }

    /// An answered one needs the audio no longer.
    private func letGo(_ woken: Woken) {
        guard woken.answered else { return }
        woken.answered = false
        mute(false)
        onRuns?(false)
    }

    // MARK: - The microphone

    /// An answered call runs without the microphone too, but the other one hears nothing.
    private func checkMicrophone() {
        let state = permissions.state(.microphone)
        guard let call = current, call.runs, !call.rings else {
            if state == .allowed && microphoneMissing { microphoneMissing = false }
            return
        }
        switch state {
        case .allowed:
            if microphoneMissing { microphoneAnswered(call, true) }
        case .denied:
            microphoneMissing = true
        case .undetermined:
            // iOS asks only over an app that is in front.
            guard inFront else { return }
            Task { microphoneAnswered(call, await permissions.request(.microphone)) }
        }
    }

    private func microphoneAnswered(_ call: Call, _ allowed: Bool) {
        guard current === call else { return }
        microphoneMissing = !allowed
        if allowed { system.microphoneAllowed() }
    }

    // MARK: - The end

    /// The user has ended the call, here or in the system.
    func systemEnded(_ id: UUID) {
        if let woken = waiting, woken.id == id {
            guard !woken.declined, woken.shows != false else { return }
            woken.declined = true
            letGo(woken)
            return
        }
        guard let call = current, call.systemId == id, call.showing != .silent else { return }
        endHere(call, tells: nil)
    }

    /// Ends the call by a decision of this device, which the core has to hear of. A start
    /// without an id is called off by `finish`.
    private func endHere(_ call: Call, tells end: CallSystemEnd?) {
        if let core = call.core {
            if call.rings { calls.decline(core) } else { calls.hangup(core) }
        }
        finish(call, tells: end, decidedHere: true)
    }

    /// Every call ends here, and only once. `decidedHere`: the core has to tell the server.
    private func finish(
        _ call: Call, tells end: CallSystemEnd?, reason: String? = nil, decidedHere: Bool = false
    ) {
        current = nil
        if let core = call.core { forget(core) }
        if let core = call.attempt?.callOff() {
            calls.hangup(core)
            forget(core)
        }
        call.attempt = nil
        if let end { tell(call, end) }
        sound.close()
        // The sound keeps it for the next call.
        mute(false)
        if microphoneMissing { microphoneMissing = false }
        tellTone()
        if call.runs { onRuns?(false) }
        // Why a call is over that only rang here is of no interest.
        if let reason, call.runs {
            shown?.phase = .over(reason: reason)
            closeSoon()
        } else {
            clearShown()
        }
        if decidedHere {
            // Not held any more if the voice kept Trail awake; that is over now too.
            holdTime()
            releaseTime(after: tellSeconds)
        } else {
            releaseTime()
        }
        if let info = later {
            later = nil
            ring(info)
        }
    }

    private func tell(_ call: Call, _ end: CallSystemEnd) {
        switch call.showing {
        case .asked: ends[call.systemId] = end
        case .silent: break
        case .never, .shown: system.ended(call.systemId, end)
        }
    }

    private func forget(_ core: String) {
        over.append(core)
        // More cannot be on the way.
        if over.count > 16 { over.removeFirst() }
    }

    private func show(_ call: Call) {
        shown = CallShown(id: call.id, peer: call.peer, name: call.name, outgoing: call.outgoing, phase: call.phase)
        pageOpen = true
    }

    private func clearShown() {
        closing?.cancel()
        closing = nil
        if shown != nil { shown = nil }
        if pageOpen { pageOpen = false }
    }

    private func closeSoon() {
        let nanoseconds = UInt64(endSeconds * 1_000_000_000)
        closing = Task { [weak self] in
            try? await Task.sleep(nanoseconds: nanoseconds)
            guard !Task.isCancelled else { return }
            self?.clearShown()
        }
    }

    // MARK: - The system

    func systemMuted(_ id: UUID, _ on: Bool) {
        let runs = waiting?.id == id ? waiting?.answered : current?.systemId == id ? current?.runs : nil
        if runs == true { mute(on) }
    }

    func systemAudio(active: Bool) {
        audioActive = active
        tellTone()
    }

    func systemReset() {
        // The audio went with the calls; the system need not say so.
        audioActive = false
        tellTone()
        if let woken = waiting { systemEnded(woken.id) }
        if let call = current, call.showing != .silent { endHere(call, tells: nil) }
    }

    private func tellTone() {
        let on = audioActive && current?.phase == .ringing
        guard on != toneOn else { return }
        toneOn = on
        onRinging?(on)
        // From now on the tone keeps Trail awake.
        if on { releaseTime() }
    }

    // MARK: - The time in the background

    private func holdTime() {
        guard time == nil else { return }
        time = HeldTime(background) { [weak self] held in self?.timeIsOver(held) }
    }

    /// An own call that rang goes on to connect: the tone stops, and until the voice comes nothing
    /// keeps Trail awake. Only on that step, so that time that ran out is not asked for again.
    private func taken(_ call: Call) {
        if call.phase == .ringing { holdTime() }
    }

    private func releaseTime() {
        time?.giveBack()
        time = nil
    }

    /// The next call takes its own time meanwhile.
    private func releaseTime(after seconds: Double) {
        time?.giveBack(after: seconds)
        time = nil
    }

    /// iOS halts Trail once the time is given back, so everything is told before that.
    private func timeIsOver(_ held: HeldTime) {
        // Of a call that is over: it only waits until the core has told of the end.
        guard held === time else { return held.giveBack(after: expiredSeconds) }
        if let woken = waiting {
            // A declined one waits on: the core may yet tell of it.
            if woken.declined { return releaseTime() }
            dropWoken(woken.answered ? .failed : .unanswered, within: expiredSeconds)
        } else if let call = current, call.outgoing, call.phase == .calling || call.phase == .ringing {
            // Not by way of the system, whose answer would come too late.
            endHere(call, tells: .failed)
            held.giveBack(after: expiredSeconds)
        } else if let call = current, call.rings {
            // Nobody would end the ringing. The core is not told: the server writes the missed call.
            tell(call, .unanswered)
            hush(call)
        } else {
            // Answered, here or by the other one: the voice may come any moment.
            releaseTime()
        }
    }

    // MARK: - App and account

    /// The app is in front, or in the background: only in front it hears of calls by itself.
    func setInFront(_ on: Bool) {
        guard on != inFront else {
            // Back from the Control Centre, say, where the network was turned on.
            if on { askUntilAnswered() }
            return
        }
        inFront = on
        calls.listen(on)
        guard on else { return }
        refreshSupport()
        checkMicrophone()
    }

    /// The network may have come only after Trail was in front.
    private func networkChanged() {
        if inFront { askUntilAnswered() }
        onNetwork?()
    }

    private func askUntilAnswered() {
        if !supportAnswered { refreshSupport() }
    }

    /// Reads whether the server connects calls: what is known at once, then the server's answer.
    /// An error leaves it as it is. One question at a time: a wish meanwhile counts only if that
    /// one fails, as it does when iOS has halted Trail over it.
    func refreshSupport() {
        guard !supportAsked else {
            supportAgain = true
            return
        }
        supportAsked = true
        supportAgain = false
        let account = account
        let calls = calls
        support.async {
            if let known = try? calls.known() {
                DispatchQueue.main.async {
                    guard account == self.account, known != self.supported else { return }
                    self.supported = known
                }
            }
            let answer = Result { try calls.available() }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                self.supportAsked = false
                self.supportSaid(answer)
            }
        }
    }

    private func supportSaid(_ answer: Result<Bool, Error>) {
        switch answer {
        case .success(let on):
            supportAnswered = true
            if on != supported { supported = on }
            onSupport?(on)
        case .failure(let error) where WakeController.code(error) == "not_signed_in":
            // There is nobody to ask until the account changes.
            supportAnswered = true
            onSupport?(false)
        case .failure:
            if supportAgain { refreshSupport() }
        }
    }

    /// The account changed: nothing of the previous one goes on or shows. The core ends its call
    /// by itself; one that rings is not declined, as it rings on at the other devices.
    func reset() {
        account += 1
        asking = false
        later = nil
        endSearch()
        dropWoken(.failed)
        if let call = current {
            if let core = call.core, !call.rings { calls.hangup(core) }
            finish(call, tells: .failed, decidedHere: !call.rings)
        }
        clearShown()
        pressedFor = nil
        message = nil
        microphoneMissing = false
        supported = false
        supportAsked = false
        supportAnswered = false
        refreshSupport()
    }
}
