import Foundation

/// Carries the sound of a call: does what the core orders, one after the other, and answers.
@MainActor
protocol CallSound: AnyObject {
    /// The answers, with the id of the call they belong to.
    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)? { get set }
    func perform(_ order: CallMediaOrder, call: String)
    /// Holds also for a connection that is opened later.
    func setMuted(_ on: Bool)
    /// Ends the connection at once and drops the orders that wait.
    func close()
}

enum CallPeerState {
    case connected, disconnected, failed
}

/// One WebRTC connection; the real one is `RTCPeer`. The main actor owns it, also its callbacks.
@MainActor
protocol CallPeer: AnyObject {
    var onCandidate: ((_ sdp: String, _ mid: String?, _ index: Int32) -> Void)? { get set }
    var onState: ((CallPeerState) -> Void)? { get set }
    /// Makes an offer and sets it as the local description.
    func offer(restart: Bool) async throws -> String
    /// Sets the offer of the other device, makes the answer to it and sets that as the local one.
    func answer(to sdp: String) async throws -> String
    func accept(answer sdp: String) async throws
    func add(sdp: String, mid: String?, index: Int32) async throws
    /// Takes this access to the relay from now on.
    func use(_ access: CallAccess)
    func setMuted(_ on: Bool)
    func close()
}

/// Keeps the order the core relies on, for one call at a time: an order begins when the one before
/// it is done, and candidates follow the description they belong to.
@MainActor
final class OrderedSound: CallSound {
    /// The connection of a call and what is still to be done with it. One that was replaced or
    /// closed is no longer `current`: whatever still comes from it is dropped.
    @MainActor
    private final class Line {
        let call: String
        let peer: CallPeer
        var waiting: [CallMediaOrder] = []
        var running = false
        /// The own candidates since an offer or answer was begun; nil while none is being made.
        var held: [CallMediaEvent]?

        init(call: String, peer: CallPeer) {
            self.call = call
            self.peer = peer
        }
    }

    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)?
    private let open: @MainActor (CallAccess) -> CallPeer?
    private var current: Line?
    private var muted = false

    init(open: @escaping @MainActor (CallAccess) -> CallPeer?) {
        self.open = open
    }

    func perform(_ order: CallMediaOrder, call: String) {
        if case .open(let access, _) = order {
            close()
            guard let peer = open(access) else { return }
            current = line(for: peer, call: call)
        }
        guard let line = current, line.call == call else { return }
        // Closing does not wait for an order that WebRTC still works on.
        if case .close = order { return close() }
        line.waiting.append(order)
        run(line)
    }

    func setMuted(_ on: Bool) {
        muted = on
        current?.peer.setMuted(on)
    }

    func close() {
        guard let line = current else { return }
        current = nil
        line.waiting = []
        line.peer.onCandidate = nil
        line.peer.onState = nil
        line.peer.close()
    }

    private func line(for peer: CallPeer, call: String) -> Line {
        let line = Line(call: call, peer: peer)
        peer.setMuted(muted)
        peer.onCandidate = { [weak self, weak line] sdp, mid, index in
            guard let self, let line else { return }
            let candidate = CallMediaEvent.candidate(sdp: sdp, mid: mid, index: index)
            if line.held != nil {
                line.held?.append(candidate)
            } else {
                self.tell(candidate, line)
            }
        }
        peer.onState = { [weak self, weak line] state in
            guard let self, let line else { return }
            switch state {
            case .connected: self.tell(.connected, line)
            case .disconnected: self.tell(.disconnected, line)
            case .failed: self.tell(.failed, line)
            }
        }
        return line
    }

    private func run(_ line: Line) {
        guard !line.running else { return }
        line.running = true
        Task {
            while !line.waiting.isEmpty {
                // An order that fails says nothing; the core ends a call that stays without sound.
                try? await carryOut(line.waiting.removeFirst(), line)
            }
            line.running = false
        }
    }

    private func carryOut(_ order: CallMediaOrder, _ line: Line) async throws {
        let peer = line.peer
        switch order {
        case .open(_, let offer):
            if offer { try await describe(line) { .offer(sdp: try await peer.offer(restart: false)) } }
        case .setOffer(let sdp):
            try await describe(line) { .answer(sdp: try await peer.answer(to: sdp)) }
        case .setAnswer(let sdp):
            try await peer.accept(answer: sdp)
        case .addCandidate(let sdp, let mid, let index):
            try await peer.add(sdp: sdp, mid: mid, index: index)
        case .restart(let access):
            peer.use(access)
            try await describe(line) { .offer(sdp: try await peer.offer(restart: true)) }
        case .renew(let access):
            peer.use(access)
        case .close:
            break  // never waits, see `perform`
        }
    }

    /// Reports the description that `make` makes, then the candidates that came meanwhile. They
    /// are dropped with it if it fails: the other device could not tell what they belong to.
    private func describe(_ line: Line, _ make: @MainActor () async throws -> CallMediaEvent) async throws {
        line.held = []
        defer { line.held = nil }
        let description = try await make()
        tell(description, line)
        for candidate in line.held ?? [] { tell(candidate, line) }
    }

    private func tell(_ event: CallMediaEvent, _ line: Line) {
        guard current === line else { return }
        onEvent?(line.call, event)
    }
}
