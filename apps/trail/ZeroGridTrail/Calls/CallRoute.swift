import AVFoundation
import Combine
import Foundation
import WebRTC

/// Where the sound of a call comes out, as iOS says it; the user may also change it in the system.
@MainActor
final class CallRoute: ObservableObject {
    @Published private(set) var speaker = false
    /// At the ear; false also with headphones.
    @Published private(set) var earpiece = false

    private var observer: NSObjectProtocol?

    init() {
        observer = NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.read() }
        }
        read()
    }

    deinit {
        if let observer { NotificationCenter.default.removeObserver(observer) }
    }

    /// Without the speaker the sound goes back to where it was: the ear or the headphones.
    func toggleSpeaker() {
        let session = RTCAudioSession.sharedInstance()
        session.lockForConfiguration()
        // If it fails, the route stays and so does the button.
        try? session.overrideOutputAudioPort(speaker ? .none : .speaker)
        session.unlockForConfiguration()
        read()
    }

    private func read() {
        let outputs = AVAudioSession.sharedInstance().currentRoute.outputs.map(\.portType)
        let speaker = outputs.contains(.builtInSpeaker)
        let earpiece = outputs.contains(.builtInReceiver)
        if speaker != self.speaker { self.speaker = speaker }
        if earpiece != self.earpiece { self.earpiece = earpiece }
    }
}
