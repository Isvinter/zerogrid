import Combine
import Foundation
import os

/// What became of one folder in `Documents/Import`.
enum ImportResult {
    case installed(RegionSummary)
    case failed(folder: String, code: String, message: String)
}

/// Background failures of the core end up in the log; the progress of a
/// download goes to whoever watches it. Recording, guidance and the
/// synchronisation go to the main thread, always later than the call that
/// caused them.
private final class Listener: CoreListener, @unchecked Sendable {
    typealias Progress = @Sendable (_ region: String, _ done: UInt64, _ total: UInt64) -> Void

    private let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "core")
    private let lock = NSLock()
    private var watcher: Progress?
    /// Only sent to on the main thread.
    let recording = PassthroughSubject<RecordingInfo, Never>()
    let guidance = PassthroughSubject<GuidanceInfo?, Never>()
    let sync = PassthroughSubject<SyncInfo, Never>()
    let toursChanged = PassthroughSubject<[String], Never>()
    let routesChanged = PassthroughSubject<[String], Never>()
    let packChanged = PassthroughSubject<Void, Never>()
    let messagesChanged = PassthroughSubject<Void, Never>()
    let live = PassthroughSubject<LiveNews, Never>()
    let livePositionsChanged = PassthroughSubject<Void, Never>()
    let bodyChanged = PassthroughSubject<Void, Never>()

    var progress: Progress? {
        get { lock.withLock { watcher } }
        set { lock.withLock { watcher = newValue } }
    }

    func onError(message: String) {
        log.error("\(message, privacy: .public)")
    }

    /// Called on the thread that runs `installRegion`.
    func onRegionProgress(region: String, done: UInt64, total: UInt64) {
        progress?(region, done, total)
    }

    func onRecording(status: RecordingInfo) {
        DispatchQueue.main.async { self.recording.send(status) }
    }

    /// Comes in the order of the changes, while the core holds a lock that
    /// keeps that order: asynchronous on purpose, so that nothing starts or
    /// stops the guidance or feeds a fix back from inside it.
    func onGuidance(status: GuidanceInfo?) {
        DispatchQueue.main.async { self.guidance.send(status) }
    }

    /// From the synchronisation's thread, with no lock held; nothing calls
    /// back into the core from inside it.
    func onSync(status: SyncInfo) {
        DispatchQueue.main.async { self.sync.send(status) }
    }

    /// A round took these tours from the server (changed, new, deleted, or files arrived).
    func onToursChanged(tracks: [String]) {
        DispatchQueue.main.async { self.toursChanged.send(tracks) }
    }

    /// A round took these routes from the server (changed, new, deleted, or their plan arrived).
    func onRoutesChanged(routes: [String]) {
        DispatchQueue.main.async { self.routesChanged.send(routes) }
    }

    /// A round took gear, packing modules or packing lists from the server.
    func onPackChanged() {
        DispatchQueue.main.async { self.packChanged.send() }
    }

    /// The body data changed: saved here, opened with the password or taken from the server.
    func onBodyChanged() {
        DispatchQueue.main.async { self.bodyChanged.send() }
    }

    /// A round took messages or contacts, or the server refused one of one's own messages.
    func onMessagesChanged() {
        DispatchQueue.main.async { self.messagesChanged.send() }
    }

    /// The own live position began, was reported or not, or ended; in the order of the changes.
    func onLive(status: LiveInfo?, ended: String) {
        DispatchQueue.main.async { self.live.send(LiveNews(status: status, ended: ended)) }
    }

    /// The positions others send changed.
    func onLivePositions() {
        DispatchQueue.main.async { self.livePositionsChanged.send() }
    }
}

/// What the core tells of calls.
enum CallNews {
    /// A call began or changed; `over` is the last of each.
    case call(CallInfo)
    /// Something to do for the sound of this call.
    case media(_ call: String, CallMediaOrder)
    /// The wake-up was for no call that still rings.
    case nothingRings
}

/// Hands on what the core tells of calls. One stream, as the order counts: an order for the
/// sound belongs to the state told before it. Returns at once, as the core says nothing to the
/// server meanwhile.
private final class CallNewsListener: CallListener, @unchecked Sendable {
    /// Only sent to on the main thread.
    let news = PassthroughSubject<CallNews, Never>()

    func onCall(call: CallInfo) { tell(.call(call)) }
    func onCallMedia(call: String, order: CallMediaOrder) { tell(.media(call, order)) }
    func onNothingRings() { tell(.nothingRings) }

    private func tell(_ news: CallNews) {
        DispatchQueue.main.async { self.news.send(news) }
    }
}

/// The Rust core and the directories it works in. One instance per app start (`shared`);
/// as thread-safe as `CoreApp` itself.
final class CoreHost {
    let core: CoreApp
    /// Region packages put here (Finder or the Files app) are installed at the next start.
    let importDirectory: URL
    /// Where the core keeps the installed regions, one folder each.
    let regionsDirectory: URL
    private let listener = Listener()
    private let callListener = CallNewsListener()

    /// `Application Support/outdoor`; `init` creates it. The regions below it
    /// can be fetched again and stay out of the backup.
    static func dataDirectory() throws -> URL {
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        return support.appendingPathComponent("outdoor", isDirectory: true)
    }

    /// A package whose files were put into `Import` itself gets a folder of its
    /// own, so that installing it removes nothing else that lies in `Import`.
    private func gatherLoosePackage() {
        let files = FileManager.default
        guard files.fileExists(atPath: importDirectory.appendingPathComponent("manifest.json").path),
              let entries = try? files.contentsOfDirectory(
                  at: importDirectory, includingPropertiesForKeys: [.isDirectoryKey], options: .skipsHiddenFiles)
        else { return }
        var folder = importDirectory.appendingPathComponent("Paket", isDirectory: true)
        var number = 2
        while files.fileExists(atPath: folder.path) {
            folder = importDirectory.appendingPathComponent("Paket \(number)", isDirectory: true)
            number += 1
        }
        guard (try? files.createDirectory(at: folder, withIntermediateDirectories: false)) != nil else { return }
        for entry in entries where (try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) != true {
            try? files.moveItem(at: entry, to: folder.appendingPathComponent(entry.lastPathComponent))
        }
    }

    static func documentsDirectory() throws -> URL {
        try FileManager.default.url(for: .documentDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    }

    convenience init(dataDirectory: URL) throws {
        try self.init(dataDirectory: dataDirectory, documentsDirectory: Self.documentsDirectory())
    }

    init(dataDirectory: URL, documentsDirectory: URL) throws {
        var regions = dataDirectory.appendingPathComponent("regions", isDirectory: true)
        try FileManager.default.createDirectory(at: regions, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try regions.setResourceValues(values)

        regionsDirectory = regions
        importDirectory = documentsDirectory.appendingPathComponent("Import", isDirectory: true)
        core = try CoreApp.open(dataDir: dataDirectory.path, listener: listener)
        // Before anything listens for calls, so that none goes unheard.
        core.setCallListener(listener: callListener)
    }

    /// Who is told about the bytes of a running download, in place of whoever
    /// was before. Called on the downloading thread, at most every 150 ms.
    func watchRegionProgress(_ watcher: (@Sendable (_ region: String, _ done: UInt64, _ total: UInt64) -> Void)?) {
        listener.progress = watcher
    }

    /// Every change of the recording, on the main thread. `appended` holds
    /// the points since the change before, so a subscriber sees each point once.
    var recordingChanges: AnyPublisher<RecordingInfo, Never> { listener.recording.eraseToAnyPublisher() }

    /// Every change of the guidance on the main thread; nil when it ended.
    var guidanceChanges: AnyPublisher<GuidanceInfo?, Never> { listener.guidance.eraseToAnyPublisher() }

    /// Every status of the synchronisation the core tells, on the main thread.
    var syncChanges: AnyPublisher<SyncInfo, Never> { listener.sync.eraseToAnyPublisher() }

    /// The ids of the tours a round of the synchronisation took from the server, on the main thread.
    var toursChanges: AnyPublisher<[String], Never> { listener.toursChanged.eraseToAnyPublisher() }

    /// The ids of the routes a round of the synchronisation took from the server, on the main thread.
    var routesChanges: AnyPublisher<[String], Never> { listener.routesChanged.eraseToAnyPublisher() }

    /// A round of the synchronisation took gear, packing modules or packing lists, on the main thread.
    var packChanges: AnyPublisher<Void, Never> { listener.packChanged.eraseToAnyPublisher() }

    /// The body data changed (saved, password given, or taken from the server), on the main thread.
    var bodyChanges: AnyPublisher<Void, Never> { listener.bodyChanged.eraseToAnyPublisher() }

    /// A round took messages or contacts, or the server refused an own message, on the main thread.
    var messagesChanges: AnyPublisher<Void, Never> { listener.messagesChanged.eraseToAnyPublisher() }

    /// Every change of the own live position, on the main thread.
    var liveChanges: AnyPublisher<LiveNews, Never> { listener.live.eraseToAnyPublisher() }

    /// The positions others send changed (`livePositions`), on the main thread.
    var livePositionsChanges: AnyPublisher<Void, Never> { listener.livePositionsChanged.eraseToAnyPublisher() }

    /// Everything the core tells of calls, in its order, on the main thread.
    var callNews: AnyPublisher<CallNews, Never> { callListener.news.eraseToAnyPublisher() }

    /// The routing data of a region, as the core names it to the engine
    /// (`<regions>/<id>/routing.tar`).
    func routingTiles(region id: String) -> String {
        regionsDirectory.appendingPathComponent(id, isDirectory: true).appendingPathComponent("routing.tar").path
    }

    /// Installs every folder in `Documents/Import` that holds a `manifest.json`.
    /// The core verifies and moves the files and removes the folder; a package
    /// it rejects stays where it is, to be fixed.
    func importPendingRegions() -> [ImportResult] {
        let files = FileManager.default
        // Also makes the folder show up in the Files app before the first import.
        try? files.createDirectory(at: importDirectory, withIntermediateDirectories: true)
        gatherLoosePackage()
        let folders = ((try? files.contentsOfDirectory(
            at: importDirectory, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? [])
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
        return folders
            .filter { files.fileExists(atPath: $0.appendingPathComponent("manifest.json").path) }
            .map { folder in
                do {
                    return .installed(try core.installLocalRegion(packageDir: folder.path))
                } catch let CoreError.Failed(code, message) {
                    return .failed(folder: folder.lastPathComponent, code: code, message: message)
                } catch {
                    return .failed(folder: folder.lastPathComponent, code: "unknown", message: describe(error))
                }
            }
    }
}

extension CoreHost {
    /// The core of this process, for the screen and for whoever runs without one.
    static let shared = OpenedOnce<CoreHost> {
        try CoreHost(dataDirectory: dataDirectory(), documentsDirectory: documentsDirectory())
    }
}

/// What to show for a failure: the core's own message instead of the Swift
/// description of its error type.
func describe(_ error: Error) -> String {
    if case CoreError.Failed(_, let message) = error { return message }
    return error.localizedDescription
}
