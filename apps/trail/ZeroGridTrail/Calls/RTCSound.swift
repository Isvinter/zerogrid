import Foundation
import os
import WebRTC

/// The WebRTC connection of a call: sound only, always through the relay. WebRTC answers on its
/// own threads; everything goes on on the main queue, in the order in which it came.
@MainActor
final class RTCPeer: NSObject, CallPeer {
    private enum Failure: Error {
        /// WebRTC gave neither a description nor an error.
        case nothing
    }

    /// Numbers out of WebRTC's statistics; nil what it does not know yet.
    private struct Flow {
        var rtt: Double?
        var jitter: Double?
        var lost = 0
        var received = 0
    }

    var onCandidate: ((_ sdp: String, _ mid: String?, _ index: Int32) -> Void)?
    var onState: ((CallPeerState) -> Void)?

    /// One for all calls: it owns WebRTC's threads and the sound device.
    private static let factory: RTCPeerConnectionFactory = {
        RTCInitializeSSL()
        return RTCPeerConnectionFactory()
    }()
    /// Never a description, a candidate or the access: only states, times and counts.
    private nonisolated static let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "call")

    private let connection: RTCPeerConnection
    private let track: RTCAudioTrack
    private var closed = false

    // For the log, in seconds of `now`.
    private let opened: TimeInterval
    private var times: CallTimes
    private var measuring: Task<Void, Never>?

    static func open(_ access: CallAccess) -> CallPeer? {
        let opened = now
        let none = RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil)
        guard let connection = factory.peerConnection(
            with: configuration(access), constraints: none, delegate: nil)
        else {
            log.notice("no connection could be made")
            return nil
        }
        // Without constraints WebRTC removes echo and noise by itself.
        let track = factory.audioTrack(withTrackId: "audio")
        guard connection.add(track, streamIds: ["call"]) != nil else {
            log.notice("the connection takes no sound")
            connection.close()
            return nil
        }
        return RTCPeer(connection, track, opened: opened)
    }

    private init(_ connection: RTCPeerConnection, _ track: RTCAudioTrack, opened: TimeInterval) {
        self.connection = connection
        self.track = track
        self.opened = opened
        times = CallTimes(opened: opened)
        super.init()
        // Nothing can have happened yet: without a description WebRTC does not begin.
        connection.delegate = self
    }

    private static func configuration(_ access: CallAccess) -> RTCConfiguration {
        let configuration = RTCConfiguration()
        configuration.iceServers = [
            RTCIceServer(urlStrings: access.urls, username: access.username, credential: access.credential)
        ]
        configuration.iceTransportPolicy = .relay
        configuration.sdpSemantics = .unifiedPlan
        configuration.continualGatheringPolicy = .gatherContinually
        return configuration
    }

    func offer(restart: Bool) async throws -> String {
        guard restart else { return try await makeOffer(restart: false) }
        return try await measuringRestart { try await makeOffer(restart: true) }
    }

    private func makeOffer(restart: Bool) async throws -> String {
        let constraints = RTCMediaConstraints(
            mandatoryConstraints: restart ? [kRTCMediaConstraintsIceRestart: kRTCMediaConstraintsValueTrue] : nil,
            optionalConstraints: nil)
        let offer = try await made("offer") { connection.offer(for: constraints, completionHandler: $0) }
        try await done("set own offer") { connection.setLocalDescription(offer, completionHandler: $0) }
        return offer.sdp
    }

    func answer(to sdp: String) async throws -> String {
        // Every offer after the first restarts ICE.
        guard connection.remoteDescription != nil else { return try await makeAnswer(to: sdp) }
        return try await measuringRestart { try await makeAnswer(to: sdp) }
    }

    private func makeAnswer(to sdp: String) async throws -> String {
        let offer = RTCSessionDescription(type: .offer, sdp: sdp)
        try await done("set offer") { connection.setRemoteDescription(offer, completionHandler: $0) }
        let none = RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil)
        let answer = try await made("answer") { connection.answer(for: none, completionHandler: $0) }
        times.restartDescribed()
        try await done("set own answer") { connection.setLocalDescription(answer, completionHandler: $0) }
        return answer.sdp
    }

    func accept(answer sdp: String) async throws {
        let answer = RTCSessionDescription(type: .answer, sdp: sdp)
        times.restartDescribed()
        do {
            try await done("set answer") { connection.setRemoteDescription(answer, completionHandler: $0) }
        } catch {
            times.restartFailed()
            throw error
        }
    }

    func add(sdp: String, mid: String?, index: Int32) async throws {
        let candidate = RTCIceCandidate(sdp: sdp, sdpMLineIndex: index, sdpMid: mid)
        try await done("add candidate") { connection.add(candidate, completionHandler: $0) }
    }

    func use(_ access: CallAccess) {
        if !connection.setConfiguration(Self.configuration(access)) {
            Self.log.notice("the new access was not taken")
        }
    }

    func setMuted(_ on: Bool) {
        track.isEnabled = !on
    }

    func close() {
        closed = true
        measuring?.cancel()
        connection.delegate = nil
        connection.close()
    }

    // MARK: WebRTC's completion handlers

    private func made(
        _ step: StaticString, _ start: (@escaping (RTCSessionDescription?, Error?) -> Void) -> Void
    ) async throws -> RTCSessionDescription {
        try await withCheckedThrowingContinuation { continuation in
            start { description, error in
                if let description {
                    continuation.resume(returning: description)
                } else {
                    Self.logFailure(step, error)
                    continuation.resume(throwing: error ?? Failure.nothing)
                }
            }
        }
    }

    private func done(
        _ step: StaticString, _ start: (@escaping (Error?) -> Void) -> Void
    ) async throws {
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            start { error in
                if let error {
                    Self.logFailure(step, error)
                    continuation.resume(throwing: error)
                } else {
                    continuation.resume()
                }
            }
        }
    }

    /// Only the number: WebRTC's text may quote a line of the description.
    private nonisolated static func logFailure(_ step: StaticString, _ error: Error?) {
        let code = (error as NSError?)?.code ?? 0
        log.notice("failed: \(step.description, privacy: .public), code \(code)")
    }

    // MARK: Measuring

    private static var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    private static func millis(since start: TimeInterval) -> Int { Int((now - start) * 1000) }

    private func measuringRestart(_ describe: () async throws -> String) async throws -> String {
        times.restartBegan(at: Self.now)
        Self.log.notice("restart begins")
        do {
            return try await describe()
        } catch {
            times.restartFailed()
            throw error
        }
    }

    private func changed(to state: CallPeerState) {
        guard !closed else { return }
        switch state {
        case .connected:
            log(times.connected(at: Self.now))
            measure()
        case .disconnected, .failed:
            Self.log.notice("\(state == .failed ? "failed" : "disconnected", privacy: .public)")
            times.brokeOff(at: Self.now)
        }
        onState?(state)
    }

    private func pathChanged() {
        guard !closed else { return }
        log(times.pathChanged(at: Self.now))
    }

    private func log(_ took: [CallTimes.Took]) {
        for took in took {
            switch took {
            case .opening(let millis): Self.log.notice("connected \(millis) ms after open")
            case .restart(let millis): Self.log.notice("connected again \(millis) ms after the restart")
            case .break(let millis): Self.log.notice("connected again \(millis) ms after the break")
            }
        }
    }

    /// Looks for the first sound from the first connection on (none can come before), then every
    /// 10 s at how well it flows.
    private func measure() {
        guard measuring == nil else { return }
        measuring = Task { [weak self] in
            let start = Self.now
            var heard = false
            while !heard, Self.now - start < 10 {
                guard let flow = await self?.flow(), !Task.isCancelled else { return }
                heard = flow.received > 0
                if !heard { try? await Task.sleep(nanoseconds: 200_000_000) }
            }
            guard let opened = self?.opened, !Task.isCancelled else { return }
            if heard {
                Self.log.notice("first sound \(Self.millis(since: opened)) ms after open")
            } else {
                Self.log.notice("no sound within 10 s of the connection")
            }
            while true {
                try? await Task.sleep(nanoseconds: 10_000_000_000)
                guard !Task.isCancelled, let flow = await self?.flow(), !Task.isCancelled else { return }
                let rtt = flow.rtt.map { Int($0 * 1000) } ?? -1
                let jitter = flow.jitter.map { Int($0 * 1000) } ?? -1
                Self.log.notice(
                    "rtt \(rtt) ms, jitter \(jitter) ms, lost \(flow.lost), received \(flow.received)")
            }
        }
    }

    private func flow() async -> Flow {
        await withCheckedContinuation { continuation in
            connection.statistics { continuation.resume(returning: Self.flow(in: $0)) }
        }
    }

    private nonisolated static func flow(in report: RTCStatisticsReport) -> Flow {
        var flow = Flow()
        for part in report.statistics.values {
            let values = part.values
            func number(_ key: String) -> NSNumber? { values[key] as? NSNumber }
            switch part.type {
            case "transport":
                // The way the sound takes now; after a restart there may be older ones.
                let pair = (values["selectedCandidatePairId"] as? String).flatMap { report.statistics[$0] }
                flow.rtt = (pair?.values["currentRoundTripTime"] as? NSNumber)?.doubleValue
            case "inbound-rtp" where values["kind"] as? String == "audio":
                flow.jitter = number("jitter")?.doubleValue
                flow.lost = number("packetsLost")?.intValue ?? 0
                flow.received = number("packetsReceived")?.intValue ?? 0
            default:
                break
            }
        }
        return flow
    }
}

/// All on WebRTC's threads. Only the queue keeps the order; a `Task` for each would not.
extension RTCPeer: RTCPeerConnectionDelegate {
    /// ICE and encryption together: `connected` means that sound can flow.
    nonisolated func peerConnection(
        _ peerConnection: RTCPeerConnection, didChange newState: RTCPeerConnectionState
    ) {
        let state: CallPeerState
        switch newState {
        case .connected: state = .connected
        case .disconnected: state = .disconnected
        case .failed: state = .failed
        default: return
        }
        DispatchQueue.main.async { self.changed(to: state) }
    }

    nonisolated func peerConnection(
        _ peerConnection: RTCPeerConnection, didGenerate candidate: RTCIceCandidate
    ) {
        let (sdp, mid, index) = (candidate.sdp, candidate.sdpMid, candidate.sdpMLineIndex)
        DispatchQueue.main.async { self.onCandidate?(sdp, mid, index) }
    }

    /// The sound takes another way, for example after a restart.
    nonisolated func peerConnection(
        _ peerConnection: RTCPeerConnection, didChangeLocalCandidate local: RTCIceCandidate,
        remoteCandidate remote: RTCIceCandidate, lastReceivedMs lastDataReceivedMs: Int32,
        changeReason reason: String
    ) {
        DispatchQueue.main.async { self.pathChanged() }
    }

    // Required, but of no interest here.
    nonisolated func peerConnection(_: RTCPeerConnection, didChange stateChanged: RTCSignalingState) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didChange newState: RTCIceConnectionState) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didChange newState: RTCIceGatheringState) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didAdd stream: RTCMediaStream) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didRemove stream: RTCMediaStream) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didRemove candidates: [RTCIceCandidate]) {}
    nonisolated func peerConnection(_: RTCPeerConnection, didOpen dataChannel: RTCDataChannel) {}
    nonisolated func peerConnectionShouldNegotiate(_: RTCPeerConnection) {}
}
