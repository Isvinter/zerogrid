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
        allowHaptics()
        locked("set up") { try session.setConfiguration(RTCAudioSessionConfiguration.webRTC()) }
    }

    /// Otherwise iOS keeps vibrations and the sounds of notifications back while the microphone is
    /// open, and the hints of the guidance would pass unnoticed.
    private func allowHaptics() {
        locked("haptics") { try session.session.setAllowHapticsAndSystemSoundsDuringRecording(true) }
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
        allowHaptics()
        locked("activate") {
            try session.setConfiguration(RTCAudioSessionConfiguration.webRTC(), active: true)
        }
        // The error may be of one property only, and the session is active all the same.
        active = session.isActive
        session.isAudioEnabled = active
        return active
    }

    func deactivate() {
        guard active else { return }
        active = false
        session.isAudioEnabled = false
        locked("deactivate") { try session.setActive(false) }
    }

    /// Of a failure only the number goes to the log.
    private func locked(_ step: StaticString, _ change: () throws -> Void) {
        session.lockForConfiguration()
        defer { session.unlockForConfiguration() }
        do {
            try change()
        } catch {
            let code = (error as NSError).code
            Self.log.notice("audio failed: \(step.description, privacy: .public), code \(code)")
        }
    }
}
