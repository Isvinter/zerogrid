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
/// A call has two ids: Trail's own, by which the system knows it from the first moment, and the
/// core's, which comes later and may change when both called each other. What the core tells comes
/// in its order on the main thread, but the id that `start` returns may come before or after it.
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

        let id = UUID()
        let peer: String
        let name: String
        let outgoing: Bool
        /// The core's id.
        var core: String?
        /// The core has told of the call by this id. Before that, news of another id are of an
        /// earlier call; after that, they mean that the id changed.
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
        /// The end, for a system that does not know the call yet.
        var end: CallSystemEnd?

        init(peer: String, name: String, outgoing: Bool) {
            self.peer = peer
            self.name = name
            self.outgoing = outgoing
            phase = outgoing ? .calling : .incoming
            showing = outgoing ? .never : .asked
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
    private final class HeldTime {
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
    /// The starts, one after the other: news of a new id belong to the oldest open attempt.
    private let starts = DispatchQueue(label: "de.zeibig.zerogrid.trail.call-start", qos: .userInitiated)
    /// Whether the server connects calls; apart, as it waits for the server.
    private let support = DispatchQueue(label: "de.zeibig.zerogrid.trail.call-support", qos: .userInitiated)
    private var watch: AnyCancellable?

    /// The call that rings or runs here.
    private var current: Call?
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
    /// Takes the reason away.
    private var closing: Task<Void, Never>?

    init(
        calls: CallCalls, system: CallSystem, sound: CallSound, network: CallNetworkWatching,
        permissions: PermissionAsking, background: BackgroundTime, news: AnyPublisher<CallNews, Never>,
        endSeconds: Double = 2, tellSeconds: Double = 2, expiredSeconds: Double = 0.5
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
        system.delegate = self
        sound.onEvent = { call, event in calls.media(call, event) }
        network.onChange = { calls.networkChanged() }
        watch = news.sink { [weak self] news in
            switch news {
            case .call(let call): self?.told(call)
            case .media(let call, let order): self?.ordered(call, order)
            case .nothingRings: break  // only after a wake-up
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
        system.end(current.id)
    }

    func toggleMute() {
        guard let current, current.runs else { return }
        let on = !muted
        // Not left to the system: who mutes must not be heard, whatever becomes of the wish.
        mute(on)
        system.setMuted(current.id, on)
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
            begin(own)
        case .shown, .never:
            system.answer(call.id)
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
        system.start(call.id, name: call.name)
    }

    func systemStarted(_ id: UUID) {
        guard let call = current, call.id == id, !call.started else { return }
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
        if info.call == later?.call {
            if case .over = info.phase { later = nil }
            return
        }
        guard let call = current else {
            if info.phase == .incoming { ring(info) }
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
    }

    private func changed(_ call: Call, _ info: CallInfo) {
        switch info.phase {
        case .incoming:
            // Told again, or the other one was faster than the own call: then it is answered.
            guard call.outgoing, !call.rings, call.phase == .calling || call.phase == .ringing else { return }
            call.rings = true
            if call.started { accept(call) }
        case .over(let reason):
            finish(call, tells: Self.systemEnd(reason), reason: reason)
        default:
            if info.phase == .connecting { taken(call) }
            call.phase = info.phase
            // From now on the voice keeps Trail awake.
            if call.phase == .talking { releaseTime() }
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
            system.connecting(call.id)
        } else if call.phase == .talking, !call.connected {
            call.connected = true
            system.connected(call.id)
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
            rang(call, await system.ring(call.id, name: call.name))
        }
    }

    /// The system shows the call, or does not let it ring ("Nicht stören").
    private func rang(_ call: Call, _ shows: Bool) {
        if call.showing == .asked { call.showing = shows ? .shown : .silent }
        if let end = call.end {
            if shows { system.ended(call.id, end) }
            return
        }
        // Answered or ended by the system already.
        guard current === call, call.rings else { return }
        if !shows {
            // Not declined: that would end it for all devices of the account.
            hush(call)
        } else if !system.showsIncoming {
            show(call)
        }
        if call.wanted { take(call) }
    }

    /// The call rings here no longer, but goes on for the core.
    private func hush(_ call: Call) {
        call.showing = .silent
        clearShown()
        releaseTime()
    }

    func systemAnswered(_ id: UUID) {
        // Not one that has ended meanwhile, or whose ringing has.
        guard let call = current, call.id == id, call.rings, !call.outgoing, call.showing != .silent else { return }
        // Who answers knows the call, whatever becomes of `ring`.
        call.showing = .shown
        call.runs = true
        // Also if the phone is locked: the page shows when Trail comes to the front.
        show(call)
        onRuns?(true)
        accept(call)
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
        guard let call = current, call.id == id, call.showing != .silent else { return }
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
        case .asked: call.end = end
        case .silent: break
        case .never, .shown: system.ended(call.id, end)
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
        guard let call = current, call.id == id, call.runs else { return }
        mute(on)
    }

    func systemAudio(active: Bool) {
        audioActive = active
        tellTone()
    }

    func systemReset() {
        // The audio went with the calls; the system need not say so.
        audioActive = false
        tellTone()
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
        if let call = current, call.outgoing, call.phase == .calling || call.phase == .ringing {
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
        guard on != inFront else { return }
        inFront = on
        calls.listen(on)
        guard on else { return }
        refreshSupport()
        checkMicrophone()
    }

    /// Reads whether the server connects calls: what is known at once, then the server's answer.
    /// An error leaves it as it is.
    func refreshSupport() {
        let account = account
        let calls = calls
        support.async {
            for read in [calls.known, calls.available] {
                guard let supported = try? read() else { continue }
                DispatchQueue.main.async {
                    guard account == self.account, supported != self.supported else { return }
                    self.supported = supported
                }
            }
        }
    }

    /// The account changed: nothing of the previous one goes on or shows. The core ends its call
    /// by itself; one that rings is not declined, as it rings on at the other devices.
    func reset() {
        account += 1
        asking = false
        later = nil
        if let call = current {
            if let core = call.core, !call.rings { calls.hangup(core) }
            finish(call, tells: .failed, decidedHere: !call.rings)
        }
        clearShown()
        pressedFor = nil
        message = nil
        microphoneMissing = false
        supported = false
        refreshSupport()
    }
}
