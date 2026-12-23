import AVFoundation

/// The one audio session of the app, for everything but calls.
final class SystemAudioSession: AudioSessionUsing {
    func use(_ purpose: AudioPurpose) throws {
        let session = AVAudioSession.sharedInstance()
        switch purpose {
        case .speech:
            try session.setCategory(
                .playback, mode: .voicePrompt, options: [.duckOthers, .interruptSpokenAudioAndMixWithOthers])
        case .playback:
            try session.setCategory(.playback, mode: .spokenAudio)
        case .recording:
            try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
        }
        try session.setActive(true)
    }

    func release() {
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
