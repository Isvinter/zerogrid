import AVFoundation
import XCTest
@testable import ZeroGridTrail

/// Notes who takes the audio and when it is given back.
@MainActor
private final class FakeSession: AudioSessionUsing {
    var events: [String] = []
    func use(_ purpose: AudioPurpose) throws { events.append("\(purpose)") }
    func release() { events.append("release") }
}

@MainActor
private final class NoteCore: MediaCore {
    let directory: URL
    var kinds: [String] = []

    init(_ directory: URL) { self.directory = directory }

    func mediaDir() -> String { directory.path }

    func addRecordingMedia(kind: String, source: String, file: String?, text: String?) throws -> MediaItem {
        kinds.append(kind)
        return MediaItem(
            id: UUID().uuidString, section: 0, kind: kind, source: source, timeMs: nil, lat: nil, lon: nil, file: file,
            text: text, transcribed: false, updatedMs: 0, fileState: "here")
    }
}

/// A call comes before the guidance's voice and the voice notes.
@MainActor
final class AudioUseTests: XCTestCase {
    private var directory: URL!
    private var session: FakeSession!
    private var use: AudioUse!

    override func setUp() async throws {
        directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        session = FakeSession()
        use = AudioUse(session)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: directory)
    }

    /// The voice speaks from the main queue; what it was told before this is done afterwards.
    private func mainQueue() async {
        await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
    }

    private func note() throws -> URL {
        let url = directory.appendingPathComponent("note.m4a")
        try MediaFakes.writeSilence(to: url)
        return url
    }

    private func media(_ core: NoteCore, notifications: NotificationCenter = .default) -> MediaController {
        MediaController(
            core: core, camera: FakeCamera(), audio: FakeAudio(), library: FakeLibrary(), picker: FakeImagePicker(),
            permissions: AllowingPermissions(), audioUse: use, notifications: notifications,
            lastFix: { nil }, isRecording: { true })
    }

    private func interruption(_ type: AVAudioSession.InterruptionType) -> Notification {
        Notification(
            name: AVAudioSession.interruptionNotification, object: nil,
            userInfo: [AVAudioSessionInterruptionTypeKey: type.rawValue])
    }

    func testNothingTakesTheAudioDuringACall() async throws {
        let speaker = SystemSpeaker(use)
        let player = VoicePlayer(use)
        let recorder = SystemAudio(use)
        speaker.speak("Jetzt rechts")
        await mainQueue()
        let spoken = try XCTUnwrap(speaker.latest)
        // Said just before the call, so it comes to the main queue during it.
        speaker.speak("In 200 m links")
        use.callRuns = true
        XCTAssertEqual(session.events, ["speech", "release"], "given back before the call")

        speaker.speak("Jetzt links")
        await mainQueue()
        player.toggle("a", url: try note())
        XCTAssertNil(player.playing)
        XCTAssertThrowsError(try recorder.start(to: directory.appendingPathComponent("new.m4a")))
        // Everybody cleans up, also after the hint that was cut off.
        speaker.speechSynthesizer(AVSpeechSynthesizer(), didCancel: spoken)
        await mainQueue()
        player.stop()
        recorder.stop()
        XCTAssertEqual(session.events, ["speech", "release"])
    }

    func testAPlayingNoteStopsWhenACallBegins() throws {
        let player = VoicePlayer(use)
        player.toggle("a", url: try note())
        XCTAssertEqual(player.playing, "a")
        use.callRuns = true
        XCTAssertNil(player.playing)
        XCTAssertEqual(session.events, ["playback", "release"])
    }

    func testAVoiceNoteIsKeptWhenACallBegins() {
        let core = NoteCore(directory)
        let media = media(core)
        media.voiceDown()
        media.voiceUp()
        XCTAssertTrue(media.voiceRecording)
        use.callRuns = true
        XCTAssertFalse(media.voiceRecording)
        XCTAssertEqual(core.kinds, ["voice"])
        XCTAssertNil(media.message)

        media.voiceDown()
        media.voiceUp()
        XCTAssertFalse(media.voiceRecording)
        XCTAssertEqual(media.message, "Während eines Anrufs geht keine Sprachnotiz")
        XCTAssertEqual(core.kinds, ["voice"])
    }

    /// A call rings in and is declined: it never took the audio through Trail, but iOS
    /// interrupted the microphone. The note ends there and is kept; the button is free again.
    func testAVoiceNoteIsKeptWhenIOSInterruptsIt() async {
        let core = NoteCore(directory)
        let center = NotificationCenter()
        let media = media(core, notifications: center)
        media.voiceDown()
        media.voiceUp()
        XCTAssertTrue(media.voiceRecording)

        center.post(interruption(.ended))
        await mainQueue()
        XCTAssertTrue(media.voiceRecording, "only the beginning of an interruption ends it")

        center.post(interruption(.began))
        await mainQueue()
        XCTAssertFalse(media.voiceRecording)
        XCTAssertEqual(core.kinds, ["voice"])
        XCTAssertNil(media.message)

        // Nothing runs: a later interruption changes nothing.
        center.post(interruption(.began))
        await mainQueue()
        XCTAssertEqual(core.kinds, ["voice"])
    }

    func testSpeechComesBackAfterTheCall() async {
        let speaker = SystemSpeaker(use)
        use.callRuns = true
        speaker.speak("Jetzt rechts")
        await mainQueue()
        XCTAssertEqual(session.events, [])
        use.callRuns = false
        await mainQueue()
        XCTAssertEqual(session.events, [], "what was missed is not made up for")
        speaker.speak("In 200 m links")
        await mainQueue()
        XCTAssertEqual(session.events, ["speech"])
    }
}
