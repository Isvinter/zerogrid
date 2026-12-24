import Foundation

/// Stands in for CallKit where there is none: in the simulator and for the UI tests. It grants every
/// wish at once, and the page of the call shows what rings. As nobody else does it here, it switches
/// the audio session itself.
@MainActor
final class AppCallSystem: CallSystem {
    weak var delegate: CallSystemDelegate?
    let showsIncoming = false

    /// nil: the sound is a stand-in too, and the audio session stays as it is.
    private let audio: CallAudio?
    /// There is one call at a time.
    private var call: UUID?
    private var active = false

    init(audio: CallAudio?) { self.audio = audio }

    func start(_ id: UUID, name: String) {
        call = id
        delegate?.systemStarted(id)
        audioOn(id)
    }

    func ring(_ id: UUID, name: String) async -> Bool {
        call = id
        return true
    }

    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void) {
        guard call == nil || call == id else { return done(false) }
        call = id
        done(true)
    }

    func rename(_ id: UUID, name: String) {}

    func answer(_ id: UUID) {
        guard call == id else { return }
        delegate?.systemAnswered(id)
        audioOn(id)
    }

    func end(_ id: UUID) {
        guard call == id else { return }
        call = nil
        delegate?.systemEnded(id)
        audioOff()
    }

    func setMuted(_ id: UUID, _ on: Bool) {
        if call == id { delegate?.systemMuted(id, on) }
    }

    func connecting(_ id: UUID) {}
    func connected(_ id: UUID) {}

    func ended(_ id: UUID, _ why: CallSystemEnd) {
        guard call == id else { return }
        call = nil
        audioOff()
    }

    func microphoneAllowed() { audio?.microphoneAllowed() }

    private func audioOn(_ id: UUID) {
        // The delegate may have ended the call at once.
        guard call == id, !active, audio?.activate() ?? true else { return }
        active = true
        delegate?.systemAudio(active: true)
    }

    private func audioOff() {
        guard active else { return }
        active = false
        audio?.deactivate()
        delegate?.systemAudio(active: false)
    }
}
