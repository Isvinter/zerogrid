import AVFoundation
import Foundation
import os
import WebRTC

/// The audio session of a call, by way of WebRTC, which must not begin with the sound before the
/// session is active. On the iPhone CallKit switches the session on and off, else the app itself.
@MainActor
final class CallAudio {
    private nonisolated static let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "call")

    private let session = RTCAudioSession.sharedInstance()
    private var active = false

    /// To be made before the first connection: with that WebRTC makes its sound device.
    init() {
        let configuration = RTCAudioSessionConfiguration.webRTC()
        configuration.category = AVAudioSession.Category.playAndRecord.rawValue
        configuration.mode = AVAudioSession.Mode.voiceChat.rawValue
        configuration.categoryOptions = [.allowBluetooth]
        RTCAudioSessionConfiguration.setWebRTC(configuration)
        session.useManualAudio = true
        session.isAudioEnabled = false
    }

    /// WebRTC opened the microphone before it was allowed: it has to begin anew to hear it.
    func microphoneAllowed() {
        guard session.isAudioEnabled else { return }
        session.isAudioEnabled = false
        session.isAudioEnabled = true
    }

    // MARK: - With CallKit

    /// Sets the session up, so that CallKit activates it the right way.
    func configure() {
        locked("set up") { try session.setConfiguration(RTCAudioSessionConfiguration.webRTC()) }
    }

    func systemActivated(_ audio: AVAudioSession) {
        guard !active else { return }
        active = true
        session.audioSessionDidActivate(audio)
        session.isAudioEnabled = true
    }

    /// May come twice: when CallKit forgets its calls, and when it gives the session back.
    func systemDeactivated(_ audio: AVAudioSession) {
        guard active else { return }
        active = false
        session.audioSessionDidDeactivate(audio)
        session.isAudioEnabled = false
    }

    // MARK: - Without CallKit

    func activate() -> Bool {
        guard !active else { return true }
        active = locked("activate") {
            try session.setConfiguration(RTCAudioSessionConfiguration.webRTC(), active: true)
        }
        session.isAudioEnabled = active
        return active
    }

    func deactivate() {
        guard active else { return }
        active = false
        session.isAudioEnabled = false
        locked("deactivate") { try session.setActive(false) }
    }

    /// False if it failed. Only the number goes to the log.
    @discardableResult
    private func locked(_ step: StaticString, _ change: () throws -> Void) -> Bool {
        session.lockForConfiguration()
        defer { session.unlockForConfiguration() }
        do {
            try change()
            return true
        } catch {
            let code = (error as NSError).code
            Self.log.notice("audio failed: \(step.description, privacy: .public), code \(code)")
            return false
        }
    }
}
