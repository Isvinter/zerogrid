import Foundation

extension CallController {
    /// The calls of the core. Once per app start: there is one CallKit and one audio session.
    convenience init(host: CoreHost, system: CallSystem) {
        let network = CallNetwork()
        network.watch()
        self.init(
            calls: CallCalls(core: host.core), system: system, sound: OrderedSound(open: RTCPeer.open),
            network: network, permissions: SystemPermissions(), background: SystemBackgroundTime(name: "Anruf"),
            news: host.callNews)
        let ringback = Ringback()
        onRinging = { $0 ? ringback.start() : ringback.stop() }
        // The voice of the guidance and the notes leave the audio to a call, also one without a screen.
        onRuns = { AudioUse.shared.callRuns = $0 }
    }
}
