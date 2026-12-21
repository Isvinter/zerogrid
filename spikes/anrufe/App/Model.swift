// Throwaway: the whole call flow of the spike in one place. Everything runs on the main queue.
//
// Signals (all JSON over anruf-signal, `to`/`from` added by the relay, `call` = caller's id):
//   ring → ringing | busy | decline → accept → offer ⇄ answer, cand … ; restart ; bye
import AVFoundation
import Foundation
import Network
import WebRTC

final class Model: NSObject, ObservableObject, RTCPeerConnectionDelegate {
    static let shared = Model()

    enum Role { case caller, callee }

    @Published var address: String
    @Published var me: String
    @Published var peer: String
    @Published var signalState = "nicht verbunden"
    @Published var callState = "frei"
    @Published var incomingFrom: String?
    @Published var inCall = false
    @Published var muted = false
    @Published var speaker = false
    @Published var stats = ""
    @Published var voipToken = ""
    @Published var lines: [String] = []

    private var telefon: Telefon { Telefon.shared }
    private let factory: RTCPeerConnectionFactory
    private var signal: Signal?
    private var pc: RTCPeerConnection?
    private var audioTrack: RTCAudioTrack?

    private var t0 = Date()
    private var role: Role?
    private var uuid: UUID?
    private var remotePeer: String?
    private var remoteCall: String?
    private var answered = false
    private var connectedOnce = false
    private var pendingCandidates: [RTCIceCandidate] = []
    private var ringTimer: Timer?
    private var ringStarted = Date()
    private var statsTimer: Timer?
    private var statsTicks = 0
    private var pushTimeout: DispatchWorkItem?
    private var firstAudio = false
    private var offlineLogged = false
    private var restartPending = false
    private var sentCandidates = 0
    private let monitor = NWPathMonitor()
    private var lastPath: String?

    override init() {
        let d = UserDefaults.standard
        address = d.string(forKey: "adresse") ?? ""
        me = d.string(forKey: "ich") ?? ""
        peer = d.string(forKey: "gegenseite") ?? ""
        RTCInitializeSSL()
        factory = RTCPeerConnectionFactory(encoderFactory: RTCDefaultVideoEncoderFactory(),
                                           decoderFactory: RTCDefaultVideoDecoderFactory())
        super.init()
    }

    // MARK: Start

    func launched() {
        let config = RTCAudioSessionConfiguration.webRTC()
        config.category = AVAudioSession.Category.playAndRecord.rawValue
        config.mode = AVAudioSession.Mode.voiceChat.rawValue
        config.categoryOptions = [.allowBluetooth]
        RTCAudioSessionConfiguration.setWebRTC(config)
        if telefon.useCallKit {
            // CallKit activates the audio session; WebRTC waits for it.
            let rtc = RTCAudioSession.sharedInstance()
            rtc.useManualAudio = true
            rtc.isAudioEnabled = false
        }
        AVAudioSession.sharedInstance().requestRecordPermission { granted in
            self.log("Mikrofon: \(granted ? "erlaubt" : "VERWEIGERT")")
        }
        monitor.pathUpdateHandler = { path in
            DispatchQueue.main.async { self.pathChanged(path) }
        }
        monitor.start(queue: .global(qos: .utility))
        if !address.isEmpty && !me.isEmpty { connect() }
    }

    func saveAndConnect() {
        let d = UserDefaults.standard
        d.set(address, forKey: "adresse")
        d.set(me, forKey: "ich")
        d.set(peer, forKey: "gegenseite")
        connect()
    }

    private func connect() {
        guard let url = URL(string: "ws://\(address)/ws?name=\(me)") else {
            log("Adresse ungültig")
            return
        }
        signal?.close()
        let s = Signal(url: url)
        s.onState = { [weak self] state in
            self?.signalState = state
            self?.log("Server: \(state)")
        }
        s.onMessage = { [weak self] message in self?.received(message) }
        s.onOpen = { [weak self] in
            guard let self else { return }
            if self.ringTimer != nil && self.role == .caller && !self.connectedOnce { self.sendRing() }
            if self.restartPending && self.pc != nil { self.doIceRestart() }
        }
        signal = s
        s.open()
    }

    func measurePing() {
        guard let url = URL(string: "http://\(address)/ping") else { return }
        let started = Date()
        var request = URLRequest(url: url)
        request.timeoutInterval = 5
        URLSession.shared.dataTask(with: request) { _, _, error in
            DispatchQueue.main.async {
                let ms = Date().timeIntervalSince(started) * 1000
                if let error {
                    self.log(String(format: "Ping FEHLER nach %.0f ms: %@", ms, error.localizedDescription))
                } else {
                    self.log(String(format: "Ping ok: %.0f ms", ms))
                }
            }
        }.resume()
    }

    // MARK: Network

    private func pathChanged(_ path: NWPath) {
        var parts: [String] = []
        if path.status != .satisfied { parts.append("kein Netz") }
        if path.usesInterfaceType(.wifi) { parts.append("WLAN") }
        if path.usesInterfaceType(.cellular) { parts.append("Mobilfunk") }
        if path.availableInterfaces.contains(where: { $0.type == .other }) { parts.append("Tunnel") }
        let text = parts.joined(separator: "+")
        defer { lastPath = text }
        guard let last = lastPath, last != text else {
            if lastPath == nil { log("Netz: \(text)") }
            return
        }
        log("Netzwechsel: \(last) → \(text)")
        guard path.status == .satisfied else { return }
        signal?.reconnect()
        if pc != nil {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.requestIceRestart(reason: "Netzwechsel") }
        }
    }

    // MARK: Outgoing

    func callTapped() {
        guard role == nil else { return }
        t0 = Date()
        let id = UUID()
        uuid = id
        role = .caller
        remotePeer = peer
        remoteCall = id.uuidString
        answered = false
        inCall = true
        callState = "rufe an …"
        log("Anruf an \(peer)")
        if signal == nil { connect() }
        if telefon.useCallKit {
            telefon.startOutgoing(id, to: peer)  // CallKit calls beginOutgoing()
        } else {
            beginOutgoing()
        }
    }

    func beginOutgoing() {
        ringStarted = Date()
        sendRing()
        ringTimer?.invalidate()
        ringTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard let self else { return }
            if Date().timeIntervalSince(self.ringStarted) > 60 {
                self.log("60 s ohne Antwort")
                self.hangupTapped()
            } else {
                self.sendRing()
            }
        }
    }

    private func sendRing() {
        send("ring")
    }

    // MARK: Incoming

    func pushArrived(completion: @escaping () -> Void) {
        t0 = Date()
        log("VoIP-Weckruf angekommen")
        guard role == nil else {
            // Apple still wants a reported call for every VoIP push.
            let extra = UUID()
            telefon.reportIncoming(extra, name: "ZeroGrid") { _ in
                self.telefon.reportEnded(extra, failed: true)
                completion()
            }
            log("schon in einem Anruf – Weckruf-Anruf sofort beendet")
            return
        }
        let id = UUID()
        uuid = id
        role = .callee
        remotePeer = nil
        remoteCall = nil
        answered = false
        callState = "klingelt (Weckruf)"
        telefon.reportIncoming(id, name: "ZeroGrid") { error in
            DispatchQueue.main.async {
                self.log(error == nil ? "CallKit-Anruf gemeldet" : "CallKit-Meldung FEHLER: \(error!.localizedDescription)")
                completion()
            }
        }
        connect()  // the old socket is probably dead after the app slept
        measurePing()
        let timeout = DispatchWorkItem { [weak self] in
            guard let self, self.role == .callee, self.remoteCall == nil, self.uuid == id else { return }
            self.log("8 s ohne Anruf vom Server – beendet")
            self.telefon.reportEnded(id, failed: true)
            self.endLocal(reason: "kein Anruf gefunden", notify: false)
        }
        pushTimeout = timeout
        DispatchQueue.main.asyncAfter(deadline: .now() + 8, execute: timeout)
    }

    private func handleRing(from: String, call: String) {
        if role == .callee, remoteCall == call {
            send("ringing")  // the caller repeats until it hears this
            return
        }
        if role == .callee, remoteCall == nil, let id = uuid {
            pushTimeout?.cancel()
            remotePeer = from
            remoteCall = call
            log("Anruf erkannt: \(from)")
            telefon.updateName(id, name: from)
            send("ringing")
            if answered { send("accept") }
            return
        }
        guard role == nil else {
            signal?.send(["type": "busy", "to": from, "call": call])
            log("besetzt an \(from) gemeldet")
            return
        }
        t0 = Date()
        let id = UUID()
        uuid = id
        role = .callee
        remotePeer = from
        remoteCall = call
        answered = false
        callState = "klingelt"
        log("Anruf von \(from)")
        send("ringing")
        if telefon.useCallKit {
            telefon.reportIncoming(id, name: from) { error in
                if let error { DispatchQueue.main.async { self.log("CallKit-Meldung FEHLER: \(error.localizedDescription)") } }
            }
        } else {
            incomingFrom = from
        }
    }

    /// The user answered, in CallKit or with the in-app button.
    func answer() {
        guard role == .callee, !answered else { return }
        answered = true
        incomingFrom = nil
        inCall = true
        callState = "verbinde …"
        log("angenommen (hier)")
        if remoteCall != nil {
            send("accept")
        } else {
            log("warte auf den Anruf vom Server …")
        }
    }

    // MARK: Signals

    private func send(_ type: String, _ extra: [String: Any] = [:]) {
        var message = extra
        message["type"] = type
        message["to"] = remotePeer ?? peer
        message["call"] = remoteCall ?? ""
        guard let signal else {
            log("nicht mit dem Server verbunden – \(type) nicht gesendet")
            return
        }
        signal.send(message)
    }

    private func received(_ message: [String: Any]) {
        let type = message["type"] as? String ?? ""
        let from = message["from"] as? String ?? ""
        let call = message["call"] as? String ?? ""
        switch type {
        case "offline":
            if !offlineLogged {
                offlineLogged = true
                log("Gegenseite nicht verbunden – jetzt den Weckruf senden; es wird jede Sekunde weiter gerufen")
            }
            return
        case "ring":
            handleRing(from: from, call: call)
            return
        default:
            break
        }
        guard call == remoteCall else {
            log("alte Botschaft \(type) ignoriert")
            return
        }
        switch type {
        case "ringing":
            guard role == .caller, ringTimer != nil, callState == "rufe an …" else { return }
            log("klingelt bei \(from)")
            callState = "klingelt bei \(from)"
            // Stop repeating the ring, keep the 60 s limit.
            ringTimer?.invalidate()
            let left = max(1, 60 - Date().timeIntervalSince(ringStarted))
            ringTimer = Timer.scheduledTimer(withTimeInterval: left, repeats: false) { [weak self] _ in
                self?.log("60 s ohne Antwort")
                self?.hangupTapped()
            }
        case "accept":
            guard role == .caller, pc == nil else { return }
            ringTimer?.invalidate()
            ringTimer = nil
            log("angenommen von \(from)")
            callState = "verbinde …"
            makePeerConnection { self.makeOffer(restart: false) }
        case "busy":
            log("besetzt")
            endLocal(reason: "besetzt", notify: true)
        case "decline":
            log("abgelehnt")
            endLocal(reason: "abgelehnt", notify: true)
        case "offer":
            guard let sdp = message["sdp"] as? String else { return }
            if pc == nil {
                makePeerConnection { self.applyOffer(sdp) }
            } else {
                applyOffer(sdp)
            }
        case "answer":
            guard let sdp = message["sdp"] as? String, let pc else { return }
            pc.setRemoteDescription(RTCSessionDescription(type: .answer, sdp: sdp)) { error in
                DispatchQueue.main.async {
                    if let error { self.log("Antwort setzen FEHLER: \(error.localizedDescription)") }
                    self.drainCandidates()
                }
            }
        case "cand":
            guard let sdp = message["sdp"] as? String else { return }
            let index = Int32(message["index"] as? Int ?? 0)
            let mid = message["mid"] as? String
            let candidate = RTCIceCandidate(sdp: sdp, sdpMLineIndex: index, sdpMid: mid)
            if let pc, pc.remoteDescription != nil {
                pc.add(candidate) { _ in }
            } else {
                pendingCandidates.append(candidate)
            }
        case "restart":
            if role == .caller {
                log("Gegenseite bittet um ICE-Neustart")
                makeOffer(restart: true)
            }
        case "bye":
            log("\(from) hat aufgelegt")
            endLocal(reason: "Gegenseite aufgelegt", notify: true)
        default:
            log("unbekannte Botschaft \(type)")
        }
    }

    // MARK: WebRTC

    private func makePeerConnection(then: @escaping () -> Void) {
        guard let url = URL(string: "http://\(address)/turn") else { return }
        let started = Date()
        URLSession.shared.dataTask(with: url) { data, _, error in
            DispatchQueue.main.async {
                guard self.role != nil else { return }
                guard let data, let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let urls = json["urls"] as? [String], let user = json["username"] as? String,
                      let password = json["credential"] as? String else {
                    self.log("Relay-Zugang FEHLER: \(error?.localizedDescription ?? "Antwort unlesbar")")
                    self.hangupTapped()
                    return
                }
                self.log(String(format: "Relay-Zugang geholt (%.0f ms)", Date().timeIntervalSince(started) * 1000))
                let config = RTCConfiguration()
                config.iceServers = [RTCIceServer(urlStrings: urls, username: user, credential: password)]
                config.iceTransportPolicy = .relay
                config.sdpSemantics = .unifiedPlan
                config.continualGatheringPolicy = .gatherContinually
                let constraints = RTCMediaConstraints(mandatoryConstraints: nil,
                                                      optionalConstraints: ["DtlsSrtpKeyAgreement": "true"])
                let made: RTCPeerConnection? = self.factory.peerConnection(with: config, constraints: constraints, delegate: self)
                guard let pc = made else {
                    self.log("PeerConnection FEHLER")
                    self.hangupTapped()
                    return
                }
                let source = self.factory.audioSource(with: RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil))
                let track = self.factory.audioTrack(with: source, trackId: "audio0")
                track.isEnabled = !self.muted
                _ = pc.add(track, streamIds: ["stream0"])
                self.audioTrack = track
                self.pc = pc
                self.sentCandidates = 0
                self.startStats()
                then()
            }
        }.resume()
    }

    private var audioConstraints: RTCMediaConstraints {
        RTCMediaConstraints(mandatoryConstraints: ["OfferToReceiveAudio": "true"], optionalConstraints: nil)
    }

    private func makeOffer(restart: Bool) {
        guard let pc else { return }
        var mandatory = ["OfferToReceiveAudio": "true"]
        if restart {
            mandatory["IceRestart"] = "true"
            log("ICE-Neustart: neues Angebot")
        }
        pc.offer(for: RTCMediaConstraints(mandatoryConstraints: mandatory, optionalConstraints: nil)) { description, error in
            DispatchQueue.main.async {
                guard let description else {
                    self.log("Angebot FEHLER: \(error?.localizedDescription ?? "?")")
                    return
                }
                pc.setLocalDescription(description) { error in
                    DispatchQueue.main.async {
                        if let error { self.log("Angebot setzen FEHLER: \(error.localizedDescription)") }
                        self.send("offer", ["sdp": description.sdp])
                    }
                }
            }
        }
    }

    private func applyOffer(_ sdp: String) {
        guard let pc else { return }
        pc.setRemoteDescription(RTCSessionDescription(type: .offer, sdp: sdp)) { error in
            DispatchQueue.main.async {
                if let error {
                    self.log("Angebot übernehmen FEHLER: \(error.localizedDescription)")
                    return
                }
                self.drainCandidates()
                pc.answer(for: self.audioConstraints) { description, error in
                    DispatchQueue.main.async {
                        guard let description else {
                            self.log("Antwort FEHLER: \(error?.localizedDescription ?? "?")")
                            return
                        }
                        pc.setLocalDescription(description) { error in
                            DispatchQueue.main.async {
                                if let error { self.log("Antwort setzen FEHLER: \(error.localizedDescription)") }
                                self.send("answer", ["sdp": description.sdp])
                            }
                        }
                    }
                }
            }
        }
    }

    private func drainCandidates() {
        guard let pc else { return }
        for candidate in pendingCandidates { pc.add(candidate) { _ in } }
        pendingCandidates.removeAll()
    }

    func requestIceRestart(reason: String) {
        guard pc != nil else { return }
        log("ICE-Neustart nötig: \(reason)")
        restartPending = true
        doIceRestart()
    }

    private func doIceRestart() {
        if role == .caller {
            makeOffer(restart: true)
        } else {
            send("restart")
        }
    }

    // MARK: RTCPeerConnectionDelegate (called on WebRTC's thread)

    func peerConnection(_ peerConnection: RTCPeerConnection, didChange stateChanged: RTCSignalingState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didAdd stream: RTCMediaStream) {
        DispatchQueue.main.async { self.log("Tonspur der Gegenseite da") }
    }
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove stream: RTCMediaStream) {}
    func peerConnectionShouldNegotiate(_ peerConnection: RTCPeerConnection) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceGatheringState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove candidates: [RTCIceCandidate]) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didOpen dataChannel: RTCDataChannel) {}

    func peerConnection(_ peerConnection: RTCPeerConnection, didGenerate candidate: RTCIceCandidate) {
        DispatchQueue.main.async {
            guard peerConnection === self.pc else { return }
            self.sentCandidates += 1
            if self.sentCandidates == 1 {
                self.log("erster eigener Kandidat: \(candidate.sdp.contains("typ relay") ? "Relay" : "NICHT Relay")")
            }
            self.send("cand", ["sdp": candidate.sdp, "mid": candidate.sdpMid ?? "", "index": Int(candidate.sdpMLineIndex)])
        }
    }

    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceConnectionState) {
        DispatchQueue.main.async {
            guard peerConnection === self.pc else { return }
            self.log("ICE: \(Self.name(newState))")
            switch newState {
            case .connected, .completed:
                self.restartPending = false
                self.callState = "im Gespräch"
                if !self.connectedOnce {
                    self.connectedOnce = true
                    if self.role == .caller, let id = self.uuid, self.telefon.useCallKit { self.telefon.outgoingConnected(id) }
                }
            case .disconnected:
                self.callState = "Verbindung wird wiederhergestellt …"
                DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
                    if self.pc === peerConnection, peerConnection.iceConnectionState == .disconnected {
                        self.requestIceRestart(reason: "3 s getrennt")
                    }
                }
            case .failed:
                self.callState = "Verbindung wird wiederhergestellt …"
                self.requestIceRestart(reason: "fehlgeschlagen")
            default:
                break
            }
        }
    }

    private static func name(_ state: RTCIceConnectionState) -> String {
        switch state {
        case .new: return "neu"
        case .checking: return "prüft"
        case .connected: return "verbunden"
        case .completed: return "fertig"
        case .failed: return "fehlgeschlagen"
        case .disconnected: return "getrennt"
        case .closed: return "geschlossen"
        default: return "?"
        }
    }

    // MARK: Statistics

    private func startStats() {
        statsTimer?.invalidate()
        statsTicks = 0
        statsTimer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            guard let self, let pc = self.pc else { return }
            pc.statistics { report in
                DispatchQueue.main.async { self.show(report) }
            }
        }
    }

    private func show(_ report: RTCStatisticsReport) {
        var rtt: Double?
        var jitter: Double?
        var lost = 0
        var received = 0
        var sent = 0
        var concealed = 0.0
        var samples = 0.0
        for (_, stat) in report.statistics {
            let v = stat.values
            switch stat.type {
            case "candidate-pair":
                if (v["state"] as? String) == "succeeded", (v["nominated"] as? NSNumber)?.boolValue == true {
                    rtt = (v["currentRoundTripTime"] as? NSNumber)?.doubleValue
                }
            case "inbound-rtp":
                if (v["kind"] as? String) == "audio" {
                    jitter = (v["jitter"] as? NSNumber)?.doubleValue
                    lost = (v["packetsLost"] as? NSNumber)?.intValue ?? 0
                    received = (v["packetsReceived"] as? NSNumber)?.intValue ?? 0
                    concealed = (v["concealedSamples"] as? NSNumber)?.doubleValue ?? 0
                    samples = (v["totalSamplesReceived"] as? NSNumber)?.doubleValue ?? 0
                }
            case "outbound-rtp":
                if (v["kind"] as? String) == "audio" {
                    sent = (v["packetsSent"] as? NSNumber)?.intValue ?? 0
                }
            default:
                break
            }
        }
        if received > 0 && !firstAudio {
            firstAudio = true
            log("erster Ton empfangen")
        }
        let lossPct = received + lost > 0 ? Double(lost) * 100 / Double(received + lost) : 0
        let concealedPct = samples > 0 ? concealed * 100 / samples : 0
        stats = String(format: "RTT: %@\nJitter: %@\nEmpfangen: %d, verloren: %d (%.1f %%)\nGesendet: %d\nÜberbrückt: %.1f %%",
                       rtt.map { String(format: "%.0f ms", $0 * 1000) } ?? "–",
                       jitter.map { String(format: "%.0f ms", $0 * 1000) } ?? "–",
                       received, lost, lossPct, sent, concealedPct)
        statsTicks += 1
        if statsTicks % 15 == 0 {
            log(stats.replacingOccurrences(of: "\n", with: " · "))
        }
    }

    // MARK: Ending and controls

    /// The user tapped "Auflegen" in the app.
    func hangupTapped() {
        if telefon.useCallKit, let id = uuid {
            telefon.requestEnd(id)  // CallKit calls hangup()
        } else {
            hangup()
        }
    }

    /// Ends the call from this side and tells the other one.
    func hangup() {
        guard role != nil else { return }
        if remotePeer != nil && remoteCall != nil {
            send(role == .callee && !answered ? "decline" : "bye")
        }
        endLocal(reason: role == .callee && !answered ? "abgelehnt (hier)" : "aufgelegt (hier)", notify: false)
    }

    func endLocal(reason: String, notify: Bool) {
        guard role != nil || pc != nil else { return }
        log("Ende: \(reason)")
        if notify, telefon.useCallKit, let id = uuid { telefon.reportEnded(id, failed: false) }
        ringTimer?.invalidate()
        ringTimer = nil
        statsTimer?.invalidate()
        statsTimer = nil
        pushTimeout?.cancel()
        pushTimeout = nil
        pc?.close()
        pc = nil
        audioTrack = nil
        pendingCandidates.removeAll()
        role = nil
        uuid = nil
        remotePeer = nil
        remoteCall = nil
        answered = false
        connectedOnce = false
        firstAudio = false
        offlineLogged = false
        restartPending = false
        incomingFrom = nil
        inCall = false
        muted = false
        speaker = false
        callState = "frei"
    }

    func setMuted(_ on: Bool) { applyMuted(on) }

    func applyMuted(_ on: Bool) {
        muted = on
        audioTrack?.isEnabled = !on
        log(on ? "stumm" : "Ton an")
    }

    func setSpeaker(_ on: Bool) {
        speaker = on
        let rtc = RTCAudioSession.sharedInstance()
        rtc.lockForConfiguration()
        do {
            try rtc.overrideOutputAudioPort(on ? .speaker : .none)
        } catch {
            log("Lautsprecher FEHLER: \(error.localizedDescription)")
        }
        rtc.unlockForConfiguration()
        log(on ? "Lautsprecher an" : "Lautsprecher aus")
    }

    // MARK: Log

    private static let clock: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()

    func log(_ text: String) {
        guard Thread.isMainThread else {
            DispatchQueue.main.async { self.log(text) }
            return
        }
        let line = String(format: "%@ +%6.2f %@", Self.clock.string(from: Date()), Date().timeIntervalSince(t0), text)
        lines.insert(line, at: 0)
        print(line)
    }
}
