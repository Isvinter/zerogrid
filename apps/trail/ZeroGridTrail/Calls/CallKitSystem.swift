import AVFoundation
import CallKit
import Foundation
import os

/// Calls by way of CallKit: iOS shows them, also on the locked screen, lets them ring, and gives
/// them the audio of the phone. CallKit answers on the main queue.
@MainActor
final class CallKitSystem: NSObject, CallSystem {
    weak var delegate: CallSystemDelegate?
    let showsIncoming = true

    /// Only ids of calls and numbers of errors, never a name.
    private nonisolated static let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "call")

    private let provider: CXProvider
    private let controller = CXCallController()
    private let audio = CallAudio()
    /// The calls whose end neither side has told yet, so that each end is told once.
    private var calls: Set<UUID> = []
    /// Those among them that CallKit took and so shows, whatever it says to a second report.
    private var taken: Set<UUID> = []
    /// Those whose first report CallKit has not answered yet.
    private var asked: Set<UUID> = []

    override init() {
        let configuration = CXProviderConfiguration()
        configuration.supportsVideo = false
        configuration.maximumCallGroups = 1
        configuration.maximumCallsPerCallGroup = 1
        configuration.supportedHandleTypes = [.generic]
        // The call list of iOS goes to iCloud.
        configuration.includesCallsInRecents = false
        provider = CXProvider(configuration: configuration)
        super.init()
        provider.setDelegate(self, queue: nil)
    }

    func start(_ id: UUID, name: String) {
        calls.insert(id)
        let action = CXStartCallAction(call: id, handle: CXHandle(type: .generic, value: name))
        request(action, "start") { [weak self] in self?.over(id) }
    }

    func ring(_ id: UUID, name: String) async -> Bool {
        await withCheckedContinuation { continuation in
            ringNow(id, name: name) { continuation.resume(returning: $0) }
        }
    }

    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void) {
        calls.insert(id)
        let first = asked.insert(id).inserted
        provider.reportNewIncomingCall(with: id, update: Self.update(name)) { error in
            DispatchQueue.main.async {
                if first { self.asked.remove(id) }
                done(self.reported(id, error, again: !first))
            }
        }
    }

    /// What CallKit says to a report; true if it shows the call.
    private func reported(_ id: UUID, _ error: Error?, again: Bool) -> Bool {
        if let error {
            // One that is shown already stays, for whatever reason the second report is refused.
            if taken.contains(id) || (again && asked.contains(id)) { return true }
            Self.logFailure("ring", error)
            calls.remove(id)
            return false
        }
        if calls.contains(id) {
            taken.insert(id)
        } else {
            // It ended here while the report was on its way: nobody else would end it there.
            provider.reportCall(with: id, endedAt: nil, reason: .failed)
        }
        return true
    }

    func rename(_ id: UUID, name: String) {
        guard calls.contains(id) else { return }
        provider.reportCall(with: id, updated: Self.update(name))
    }

    func answer(_ id: UUID) {
        // If CallKit refuses, it goes on ringing.
        request(CXAnswerCallAction(call: id), "answer") {}
    }

    func end(_ id: UUID) {
        request(CXEndCallAction(call: id), "end") { [weak self] in
            guard let self else { return }
            // CallKit may still show the call.
            if calls.contains(id) { provider.reportCall(with: id, endedAt: nil, reason: .failed) }
            over(id)
        }
    }

    func setMuted(_ id: UUID, _ on: Bool) {
        request(CXSetMutedCallAction(call: id, muted: on), "mute") {}
    }

    func connecting(_ id: UUID) {
        provider.reportOutgoingCall(with: id, startedConnectingAt: nil)
    }

    func connected(_ id: UUID) {
        provider.reportOutgoingCall(with: id, connectedAt: nil)
    }

    func ended(_ id: UUID, _ why: CallSystemEnd) {
        guard calls.remove(id) != nil else { return }
        taken.remove(id)
        let reason: CXCallEndedReason
        switch why {
        case .remote: reason = .remoteEnded
        case .unanswered: reason = .unanswered
        case .elsewhere: reason = .answeredElsewhere
        case .failed: reason = .failed
        }
        provider.reportCall(with: id, endedAt: nil, reason: reason)
    }

    func microphoneAllowed() { audio.microphoneAllowed() }

    /// The call ended by a wish of the user, or because CallKit does not take it.
    private func over(_ id: UUID) {
        guard calls.remove(id) != nil else { return }
        taken.remove(id)
        delegate?.systemEnded(id)
    }

    private func request(_ action: CXAction, _ step: StaticString, refused: @escaping @MainActor () -> Void) {
        controller.request(CXTransaction(action: action)) { error in
            guard let error else { return }
            Self.logFailure(step, error)
            DispatchQueue.main.async { refused() }
        }
    }

    private nonisolated static func logFailure(_ step: StaticString, _ error: Error) {
        let code = (error as NSError).code
        log.notice("CallKit refused: \(step.description, privacy: .public), code \(code)")
    }

    /// A call that knows only its two ends: no holding, no groups, no tones.
    private nonisolated static func update(_ name: String) -> CXCallUpdate {
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: name)
        update.localizedCallerName = name
        update.hasVideo = false
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        return update
    }
}

/// Every wish is granted at once: the core and the sound follow in their own time.
extension CallKitSystem: CXProviderDelegate {
    nonisolated func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        MainActor.assumeIsolated {
            // Given up before CallKit came to it: nobody would end it.
            guard calls.contains(action.callUUID) else { return action.fail() }
            audio.configure()
            action.fulfill()
            provider.reportCall(with: action.callUUID, updated: Self.update(action.handle.value))
            delegate?.systemStarted(action.callUUID)
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        MainActor.assumeIsolated {
            guard calls.contains(action.callUUID) else { return action.fail() }
            // First, as the voice and the notes of Trail let go of the audio with it.
            delegate?.systemAnswered(action.callUUID)
            audio.configure()
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        MainActor.assumeIsolated {
            over(action.callUUID)
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        MainActor.assumeIsolated {
            delegate?.systemMuted(action.callUUID, action.isMuted)
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        MainActor.assumeIsolated {
            audio.systemActivated(audioSession)
            delegate?.systemAudio(active: true)
        }
    }

    nonisolated func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        MainActor.assumeIsolated {
            audio.systemDeactivated(audioSession)
            delegate?.systemAudio(active: false)
        }
    }

    nonisolated func providerDidReset(_ provider: CXProvider) {
        MainActor.assumeIsolated {
            audio.systemDeactivated(AVAudioSession.sharedInstance())
            calls = []
            taken = []
            delegate?.systemReset()
        }
    }
}
