import Foundation

/// Why a call is over that the user did not end here.
enum CallSystemEnd {
    case remote, unanswered, elsewhere, failed
}

/// CallKit or, in the simulator, the app itself. `id` is made by Trail and stays for the whole
/// call, also when the core's id changes.
///
/// `start`, `answer`, `end` and `setMuted` are wishes: the call goes on only once the delegate
/// hears of it, which may be before they return.
@MainActor
protocol CallSystem: AnyObject {
    /// Held weakly.
    var delegate: CallSystemDelegate? { get set }
    /// The system shows a call that rings; otherwise the app shows its own page.
    var showsIncoming: Bool { get }
    func start(_ id: UUID, name: String)
    /// Returns once the system shows the call; false: iOS does not let it ring.
    func ring(_ id: UUID, name: String) async -> Bool
    /// Shows a call before it returns, as Apple wants after a push; `done` hears whether iOS shows
    /// it. Also for a call that is shown already: then nothing changes, and `done` hears yes.
    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void)
    /// The name of a call that is shown.
    func rename(_ id: UUID, name: String)
    func answer(_ id: UUID)
    /// Followed by `systemEnded` in any case, also if the system refuses.
    func end(_ id: UUID)
    func setMuted(_ id: UUID, _ on: Bool)
    /// Only for an own call: it was answered.
    func connecting(_ id: UUID)
    /// Only for an own call: the other one is heard.
    func connected(_ id: UUID)
    /// The call is over; no `systemEnded` follows.
    func ended(_ id: UUID, _ why: CallSystemEnd)
    /// The microphone was allowed while a call runs already.
    func microphoneAllowed()
}

@MainActor
protocol CallSystemDelegate: AnyObject {
    func systemStarted(_ id: UUID)
    func systemAnswered(_ id: UUID)
    func systemEnded(_ id: UUID)
    func systemMuted(_ id: UUID, _ on: Bool)
    func systemAudio(active: Bool)
    /// The system has forgotten every call.
    func systemReset()
}
