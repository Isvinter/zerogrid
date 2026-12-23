import Combine
import Foundation

/// What Trail itself, apart from calls, needs the audio of the phone for.
enum AudioPurpose {
    /// The hints of the guidance; other audio goes on, but lower.
    case speech
    /// A voice note is played.
    case playback
    /// A voice note is spoken.
    case recording
}

/// The audio session as the app takes it and gives it back. Replaced in the tests.
@MainActor
protocol AudioSessionUsing: AnyObject {
    func use(_ purpose: AudioPurpose) throws
    func release()
}

/// Who may use the audio of the phone: a call comes before everything else. The guidance's voice
/// and the voice notes take the audio only through here, so none of them can set it up anew or
/// switch it off while the call has it.
@MainActor
final class AudioUse: ObservableObject {
    enum Failure: LocalizedError {
        case call
        var errorDescription: String? { "Es läuft gerade ein Anruf." }
    }

    static let shared = AudioUse(SystemAudioSession())

    /// From the own calling or the answering until the end; set before the call takes the audio.
    @Published var callRuns = false {
        willSet { if newValue && !callRuns { callBegins.send() } }
    }
    /// A call is about to take the audio: whoever uses it stops now and gives it back.
    /// `callRuns` is still false then.
    let callBegins = PassthroughSubject<Void, Never>()

    private let session: AudioSessionUsing

    init(_ session: AudioSessionUsing) { self.session = session }

    /// Fails during a call.
    func take(_ purpose: AudioPurpose) throws {
        guard !callRuns else { throw Failure.call }
        try session.use(purpose)
    }

    /// During a call there is nothing to give back: who had the audio gave it back before.
    func release() {
        if !callRuns { session.release() }
    }
}
