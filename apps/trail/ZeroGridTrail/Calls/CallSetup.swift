import Foundation

extension CallController {
    /// The calls of the core. Once per app start: there is one CallKit and one audio session.
    convenience init(host: CoreHost) {
        // Before the first connection is opened: with that WebRTC takes the audio as it is set up.
        #if targetEnvironment(simulator)
        let system = AppCallSystem(audio: CallAudio())
        #else
        let system = CallKitSystem()
        #endif
        let network = CallNetwork()
        network.watch()
        self.init(
            calls: CallCalls(core: host.core), system: system, sound: OrderedSound(open: RTCPeer.open),
            network: network, permissions: SystemPermissions(), background: SystemBackgroundTime(name: "Anruf"),
            news: host.callNews)
        let ringback = Ringback()
        onRinging = { $0 ? ringback.start() : ringback.stop() }
    }
}
