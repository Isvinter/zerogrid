// Throwaway: CallKit + PushKit. In the simulator neither runs; the app shows its own buttons.
import AVFoundation
import CallKit
import PushKit
import WebRTC

final class Telefon: NSObject, CXProviderDelegate, PKPushRegistryDelegate {
    static let shared = Telefon()

    #if targetEnvironment(simulator)
    let useCallKit = false
    #else
    let useCallKit = true
    #endif

    private lazy var provider: CXProvider = {
        let config = CXProviderConfiguration()
        config.supportsVideo = false
        config.maximumCallGroups = 1
        config.maximumCallsPerCallGroup = 1
        config.supportedHandleTypes = [.generic]
        // User decision: calls never go into the iOS call list (it syncs to iCloud).
        config.includesCallsInRecents = false
        return CXProvider(configuration: config)
    }()
    private let controller = CXCallController()
    private var registry: PKPushRegistry?

    private var model: Model { Model.shared }

    func setUp() {
        guard useCallKit else { return }
        provider.setDelegate(self, queue: nil)
        let registry = PKPushRegistry(queue: .main)
        registry.delegate = self
        registry.desiredPushTypes = [.voIP]
        self.registry = registry
    }

    // MARK: Requests from the app

    func startOutgoing(_ uuid: UUID, to name: String) {
        let action = CXStartCallAction(call: uuid, handle: CXHandle(type: .generic, value: name))
        controller.request(CXTransaction(action: action)) { error in
            if let error { DispatchQueue.main.async { self.model.log("CallKit Start abgelehnt: \(error.localizedDescription)") } }
        }
    }

    func reportIncoming(_ uuid: UUID, name: String, completion: @escaping (Error?) -> Void) {
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: name)
        update.localizedCallerName = name
        update.hasVideo = false
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        provider.reportNewIncomingCall(with: uuid, update: update, completion: completion)
    }

    func updateName(_ uuid: UUID, name: String) {
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: name)
        update.localizedCallerName = name
        provider.reportCall(with: uuid, updated: update)
    }

    func outgoingConnecting(_ uuid: UUID) { provider.reportOutgoingCall(with: uuid, startedConnectingAt: nil) }
    func outgoingConnected(_ uuid: UUID) { provider.reportOutgoingCall(with: uuid, connectedAt: nil) }

    /// The other side or the network ended the call.
    func reportEnded(_ uuid: UUID, failed: Bool) {
        provider.reportCall(with: uuid, endedAt: nil, reason: failed ? .failed : .remoteEnded)
    }

    /// The user ended the call in the app.
    func requestEnd(_ uuid: UUID) {
        controller.request(CXTransaction(action: CXEndCallAction(call: uuid))) { error in
            if error != nil { self.provider.reportCall(with: uuid, endedAt: nil, reason: .remoteEnded) }
        }
    }

    // MARK: CXProviderDelegate

    func providerDidReset(_ provider: CXProvider) {
        model.log("CallKit: zurückgesetzt")
        model.endLocal(reason: "CallKit zurückgesetzt", notify: true)
    }

    func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        configureAudio()
        model.beginOutgoing()
        provider.reportOutgoingCall(with: action.callUUID, startedConnectingAt: nil)
        action.fulfill()
    }

    func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        configureAudio()
        model.answer()
        action.fulfill()
    }

    func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        model.hangup()
        action.fulfill()
    }

    func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        model.applyMuted(action.isMuted)
        action.fulfill()
    }

    func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        model.log("Audio aktiv (CallKit)")
        let rtc = RTCAudioSession.sharedInstance()
        rtc.audioSessionDidActivate(audioSession)
        rtc.isAudioEnabled = true
    }

    func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        model.log("Audio aus (CallKit)")
        let rtc = RTCAudioSession.sharedInstance()
        rtc.audioSessionDidDeactivate(audioSession)
        rtc.isAudioEnabled = false
    }

    private func configureAudio() {
        let rtc = RTCAudioSession.sharedInstance()
        rtc.lockForConfiguration()
        do {
            try rtc.setConfiguration(RTCAudioSessionConfiguration.webRTC())
        } catch {
            model.log("Audio einstellen fehlgeschlagen: \(error.localizedDescription)")
        }
        rtc.unlockForConfiguration()
    }

    // MARK: PKPushRegistryDelegate

    func pushRegistry(_ registry: PKPushRegistry, didUpdate pushCredentials: PKPushCredentials, for type: PKPushType) {
        let token = pushCredentials.token.map { String(format: "%02x", $0) }.joined()
        model.voipToken = token
        model.log("VoIP-Kennzeichen erhalten")
    }

    func pushRegistry(_ registry: PKPushRegistry, didInvalidatePushTokenFor type: PKPushType) {
        model.voipToken = ""
        model.log("VoIP-Kennzeichen ungültig")
    }

    func pushRegistry(_ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
                      for type: PKPushType, completion: @escaping () -> Void) {
        // Apple's rule: report a call right now, before anything else.
        model.pushArrived(completion: completion)
    }
}
