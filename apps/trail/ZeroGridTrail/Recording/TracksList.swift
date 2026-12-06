import Combine
import SwiftUI

/// The recorded tracks: the list, and the one being looked at, which the map shows.
@MainActor
final class TracksController: ObservableObject {
    @Published private(set) var tracks: [TrackSummary] = []
    /// The track being looked at, with the GPX file to share.
    @Published private(set) var selected: TrackView?
    @Published private(set) var shareFile: URL?
    /// "Tour exportieren": the package is being built.
    @Published private(set) var exporting = false
    /// The built package, while the share sheet shows it.
    @Published private(set) var exportFile: URL?
    @Published var message: String?
    /// The saved lists show the tracks rather than the routes.
    @Published var listShown = false
    /// "Abschnitte bearbeiten" is on: sections can be chosen and changed.
    @Published private(set) var editing = false
    /// The section chosen on the map or in the list.
    @Published private(set) var selectedSection: SectionRef?
    /// The chosen section of the recording that runs, as the core has it now.
    @Published private(set) var recordingSection: TrackSection?
    /// The recording that runs, while one of its sections is chosen: its photos and notes.
    @Published private(set) var recordingView: TrackView?
    /// Voice notes being turned into text.
    @Published private(set) var transcribing: Set<String> = []
    /// A photo or note to delete, once the user agrees.
    @Published var confirmDelete: MediaItem?
    /// The speech recognition was refused: the hint says where to allow it.
    @Published var blocked: MediaPermission?
    /// Turns voice notes into text, on the device only.
    var transcriber: Transcribing = SystemTranscriber()
    var permissions: PermissionAsking = SystemPermissions()
    static let noOnDeviceMessage = "Umwandeln geht für Deutsch auf diesem iPhone nur mit Netz. Das Audio bleibt."
    /// A row was tapped outside "Abschnitte bearbeiten": the mode is to change.
    var onWantsEditing: (() -> Void)?
    /// A section was chosen: a chosen leg of the route goes.
    var onSectionChosen: (() -> Void)?
    /// A track is opened; the map is fitted to it.
    var onOpen: (() -> Void)?
    /// The tracks or what Base gets of them changed (recorded, renamed, sections, photos, notes, deleted).
    var onChanged: (() -> Void)?
    /// Builds the package of a tour at a path; slow for a long tour, so off the main thread.
    var buildTour: @Sendable (_ id: String, _ path: String, _ utcOffsetMin: Int32) throws -> Void

    private let core: CoreApp
    private let overlay: TrackOverlay?
    private var watch: AnyCancellable?

    init(core: CoreApp, overlay: TrackOverlay?, recordingChanges: AnyPublisher<RecordingInfo, Never>) {
        self.core = core
        self.overlay = overlay
        buildTour = { [core] id, path, offset in try core.exportTour(id: id, path: path, utcOffsetMin: offset) }
        // A finished recording is a new track; its sections are no longer chosen.
        watch = recordingChanges.map(\.phase).removeDuplicates().filter { $0 == "idle" }.sink { [weak self] _ in
            guard let self else { return }
            if case .recording = self.selectedSection { self.select(nil) }
            self.refresh()
        }
    }

    func refresh() {
        do {
            tracks = try core.listTracks().sorted { $0.startedMs > $1.startedMs }
            onChanged?()
        } catch {
            message = "Die Tracks konnten nicht gelesen werden: \(describe(error))"
        }
    }

    func open(_ track: TrackSummary) {
        do {
            let view = try core.trackDetail(id: track.id)
            selected = view
            onOpen?()
            overlay?.show(track: view.segments, rests: Self.rests(view))
            if case .track = selectedSection { selectedSection = nil }
            // Its photos and voice notes are fetched from the server (over mobile data only if allowed).
            if !track.sync.isEmpty { try? core.syncFetchTrack(id: track.id) }
            shareFile = try gpx(for: view)
        } catch {
            message = "Der Track konnte nicht geöffnet werden: \(describe(error))"
        }
    }

    /// A tour of the account whose points are not on this iPhone yet: no
    /// line on the map, no export, no sending to Base until they are. The
    /// core tells; a synchronised tour that has no points is not missing any.
    nonisolated static func pointsMissing(_ view: TrackView) -> Bool {
        !view.pointsHere
    }

    // MARK: Synchronisation

    /// A round took these tours from the server. The list is read again; the
    /// tour looked at is read again too, or closes with a notice if it was
    /// deleted on another device. What is being typed (a name, a note) lives
    /// in the views and sheets and stays, as after any other change.
    func toursSynced(_ ids: [String]) {
        refresh()
        guard let open = selected, ids.contains(open.summary.id) else { return }
        guard tracks.contains(where: { $0.id == open.summary.id }) else {
            close()
            message = SyncTexts.deletedElsewhere
            return
        }
        guard let view = try? core.trackDetail(id: open.summary.id) else { return }
        reloaded(view, before: open)
        // A photo or voice note added on another device while the tour is
        // looked at: it is wanted like those that were there on opening.
        // Once asked for, a file is "fetching", so this asks once for each.
        if view.media.contains(where: { $0.fileState == "on_demand" }) {
            try? core.syncFetchTrack(id: view.summary.id)
        }
    }

    /// The account changed (signed in, out, or its tours deleted from the
    /// iPhone): the list is read again; a tour that is gone closes.
    func accountChanged() {
        refresh()
        if let open = selected, !tracks.contains(where: { $0.id == open.summary.id }) { close() }
    }

    /// Takes over a tour read again while it is looked at. The map is fitted
    /// anew only if its points changed (they arrived).
    private func reloaded(_ view: TrackView, before: TrackView) {
        selected = view
        if view.segments != before.segments {
            overlay?.show(track: view.segments, rests: Self.rests(view))
            if case .track = selectedSection { selectedSection = nil }
        } else {
            overlay?.setTrackRests(Self.rests(view))
            if case .track(let index) = selectedSection, !view.sections.contains(where: { Int($0.index) == index }) {
                select(nil)
            }
        }
        shareFile = try? gpx(for: view)
    }

    /// From the detail: another activity for one section, not a rest.
    func setSectionActivity(index: Int, activity: String) {
        guard let track = selected, index >= 0 else { return }
        do {
            let view = try core.setSectionActivity(id: track.summary.id, index: UInt32(index), activity: activity)
            selected = view
            overlay?.setTrackRests(Self.rests(view))
            shareFile = try gpx(for: view)
            refresh()
        } catch {
            message = "Die Sportart konnte nicht geändert werden: \(describe(error))"
        }
    }

    /// "10:05"
    nonisolated static func time(_ ms: Int64) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "de_DE")
        formatter.dateFormat = "HH:mm"
        return formatter.string(from: Date(timeIntervalSince1970: Double(ms) / 1000))
    }

    nonisolated static func rests(_ view: TrackView) -> Set<Int> {
        Set(view.sections.filter(\.rest).map { Int($0.index) })
    }

    /// "Abschnitte bearbeiten" on or off; off, the choice goes.
    func setEditing(_ on: Bool) {
        editing = on
        overlay?.showsSections = on
        if !on { select(nil) }
    }

    /// Chooses a section on the map or in the list, or none.
    func select(_ section: SectionRef?) {
        if let section, !editing { onWantsEditing?() }
        selectedSection = section
        overlay?.select(section)
        recordingSection = nil
        recordingView = nil
        if case .recording(let index) = section, let id = core.recordingStatus().trackId {
            recordingView = try? core.trackDetail(id: id)
            recordingSection = recordingView?.sections.first { Int($0.index) == index }
        }
        if section != nil { onSectionChosen?() }
    }

    func close() {
        if case .track = selectedSection { select(nil) }
        selected = nil
        shareFile = nil
        finishExport()
        overlay?.show(track: nil)
    }

    func rename(_ track: TrackSummary, to name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        do {
            try core.renameTrack(id: track.id, name: name)
            refresh()
            if selected?.summary.id == track.id {
                selected?.summary.name = name
                if let view = selected { shareFile = try gpx(for: view) }
            }
        } catch {
            message = "Der Track konnte nicht umbenannt werden: \(describe(error))"
        }
    }

    func delete(_ track: TrackSummary) {
        do {
            try core.deleteTrack(id: track.id)
            if selected?.summary.id == track.id { close() }
            refresh()
        } catch {
            message = "Der Track konnte nicht gelöscht werden: \(describe(error))"
        }
    }

    // MARK: Photos and notes

    /// The photos and notes of a section (`nil`: the whole tour) of the track looked at.
    func media(for section: Int?) -> [MediaItem] {
        Self.media(of: selected, section: section)
    }

    nonisolated static func media(of view: TrackView?, section: Int?) -> [MediaItem] {
        view?.media.filter { $0.section.map(Int.init) == section } ?? []
    }

    /// Where the file of a photo or voice note lies.
    func fileURL(_ item: MediaItem) -> URL? {
        guard let file = item.file else { return nil }
        return URL(fileURLWithPath: core.mediaDir(), isDirectory: true).deletingLastPathComponent()
            .appendingPathComponent(file)
    }

    /// The photo or note and its track, in the track looked at or the recording.
    private func find(_ id: String) -> (MediaItem, String)? {
        for view in [selected, recordingView].compactMap({ $0 }) {
            if let item = view.media.first(where: { $0.id == id }) { return (item, view.summary.id) }
        }
        return nil
    }

    /// The photos and notes of `track` changed: what shows it is read anew.
    func mediaChanged(track: String) {
        onChanged?()
        if selected?.summary.id == track, let view = try? core.trackDetail(id: track) {
            selected = view
        }
        if let view = recordingView, view.summary.id == track, let fresh = try? core.trackDetail(id: track) {
            recordingView = fresh
            if let index = recordingSection?.index {
                recordingSection = fresh.sections.first { $0.index == index }
            }
        }
    }

    /// "Notiz" for a section or the whole tour; its time is the start of the section.
    func addNote(track: String, section: Int?, text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        do {
            _ = try core.addTrackMedia(
                trackId: track, section: section.map(UInt32.init),
                input: MediaInput(kind: "text", source: "typed", file: nil, text: text, timeMs: nil, lat: nil, lon: nil))
            mediaChanged(track: track)
        } catch {
            message = "Die Notiz konnte nicht gespeichert werden: \(describe(error))"
        }
    }

    /// "Bild einfügen": copies of the pictures go to `media/` in their own
    /// format, with time and place from their metadata if they have any.
    func insertImages(track: String, section: Int?, files: [URL]) {
        let directory = URL(fileURLWithPath: core.mediaDir(), isDirectory: true)
        for file in files {
            let (url, relative) = MediaController.newFileURL(in: directory, ext: LibraryImport.fileExtension(of: file))
            do {
                try FileManager.default.copyItem(at: file, to: url)
                let found = LibraryImport.metadata(of: url)
                _ = try core.addTrackMedia(
                    trackId: track, section: section.map(UInt32.init),
                    input: MediaInput(
                        kind: "photo", source: "library", file: relative, text: nil, timeMs: found.timeMs,
                        lat: found.lat, lon: found.lon))
            } catch {
                try? FileManager.default.removeItem(at: url)
                message = "Das Bild konnte nicht eingefügt werden: \(describe(error))"
            }
        }
        // The copies of the picker, each choice in a folder of its own.
        for folder in Set(files.map { $0.deletingLastPathComponent() }) {
            try? FileManager.default.removeItem(at: folder)
        }
        mediaChanged(track: track)
    }

    /// The text of a note or voice note changed; an empty note is offered for deleting.
    func editText(id: String, text: String) {
        guard let (item, track) = find(id) else { return }
        do {
            _ = try core.setMediaText(id: id, text: text.trimmingCharacters(in: .whitespacesAndNewlines))
            mediaChanged(track: track)
        } catch CoreError.Failed(let code, _) where code == "invalid_media" {
            confirmDelete = item
        } catch {
            message = "Die Notiz konnte nicht geändert werden: \(describe(error))"
        }
    }

    /// Deletes the photo or note and Trail's copy of its file (never the picture in the library).
    func delete(id: String) {
        let track = find(id)?.1
        do {
            try core.deleteMedia(id: id)
            if let track { mediaChanged(track: track) }
        } catch {
            message = "Das konnte nicht gelöscht werden: \(describe(error))"
        }
    }

    /// "In Text umwandeln": on the device only; the audio stays.
    func transcribe(id: String) async {
        guard let (item, track) = find(id), item.kind == "voice", item.fileState == "here", let url = fileURL(item)
        else { return }
        guard transcriber.supportsOnDevice else {
            message = Self.noOnDeviceMessage
            return
        }
        guard await permissions.request(.speech) else {
            blocked = .speech
            return
        }
        transcribing.insert(id)
        defer { transcribing.remove(id) }
        do {
            let text = try await transcriber.transcribe(url).trimmingCharacters(in: .whitespacesAndNewlines)
            guard !text.isEmpty else {
                message = "In der Sprachnotiz wurde nichts erkannt."
                return
            }
            _ = try core.setMediaTranscript(id: id, text: text)
            mediaChanged(track: track)
        } catch {
            message = "Die Sprachnotiz konnte nicht umgewandelt werden: \(describe(error))"
        }
    }

    /// The voice notes of the track looked at that have no text yet.
    var untranscribed: [MediaItem] {
        selected?.media.filter {
            $0.kind == "voice" && !$0.transcribed && ($0.text ?? "").isEmpty && $0.fileState == "here"
        } ?? []
    }

    /// "Alle umwandeln": each voice note of the tour without text, one after the other.
    func transcribeAll() async {
        let pending = untranscribed
        guard !pending.isEmpty else { return }
        guard transcriber.supportsOnDevice else {
            message = Self.noOnDeviceMessage
            return
        }
        for item in pending {
            await transcribe(id: item.id)
            if blocked != nil { return }
        }
    }

    // MARK: Package

    static let noSpaceMessage = "Nicht genug freier Speicher für das Paket."
    static let exportFailedMessage = "Das Paket konnte nicht gebaut werden."

    /// `tmp/tours`: one folder per exported tour, emptied after sharing and at each start.
    nonisolated static var toursDirectory: URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("tours", isDirectory: true)
    }

    /// Where the package of `track` goes: `tmp/tours/<id>/<Name oder Datum>.zip`.
    nonisolated static func packageURL(_ track: TrackSummary) -> URL {
        let name = (fileName(track) as NSString).deletingPathExtension + ".zip"
        return toursDirectory.appendingPathComponent(track.id, isDirectory: true).appendingPathComponent(name)
    }

    /// The offset of local time at the start of the tour, in minutes.
    nonisolated static func utcOffsetMin(_ track: TrackSummary, in zone: TimeZone = .current) -> Int32 {
        let start = Date(timeIntervalSince1970: Double(track.startedMs) / 1000)
        return Int32(zone.secondsFromGMT(for: start) / 60)
    }

    /// "Tour exportieren": the core builds the ZIP in the background, then the share sheet offers it.
    func exportTour() async {
        guard let track = selected?.summary, !exporting else { return }
        let file = Self.packageURL(track)
        let folder = file.deletingLastPathComponent()
        let offset = Self.utcOffsetMin(track)
        let build = buildTour
        exporting = true
        defer { exporting = false }
        let result = await Task.detached(priority: .userInitiated) {
            Result {
                try? FileManager.default.removeItem(at: folder)
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                try build(track.id, file.path, offset)
            }
        }.value
        switch result {
        case .success where selected?.summary.id == track.id:
            exportFile = file
        case .success:
            // The track was closed meanwhile: nobody shares the package.
            try? FileManager.default.removeItem(at: folder)
        case .failure(let error):
            try? FileManager.default.removeItem(at: folder)
            if case CoreError.Failed(let code, _) = error, code == "export_no_space" {
                message = Self.noSpaceMessage
            } else {
                message = Self.exportFailedMessage
            }
        }
    }

    /// The share sheet closed, shared or not: the package goes.
    func finishExport() {
        guard let file = exportFile else { return }
        exportFile = nil
        try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
    }

    /// For the UI tests: whether a package lies in `tmp/tours`.
    var exportStatus: String {
        let folders = (try? FileManager.default.contentsOfDirectory(atPath: Self.toursDirectory.path)) ?? []
        return folders.isEmpty ? "none" : "file"
    }

    /// At the start: packages left over when the app ended while sharing.
    nonisolated static func removeLeftoverPackages() {
        try? FileManager.default.removeItem(at: toursDirectory)
    }

    /// The GPX file to share; nil while the points are not on this iPhone.
    private func gpx(for view: TrackView) throws -> URL? {
        Self.pointsMissing(view) ? nil : try writeGPX(view.summary)
    }

    /// `<Name oder Datum>.gpx` in a folder of its own in the temporary directory.
    private func writeGPX(_ track: TrackSummary) throws -> URL {
        let gpx = try core.exportTrackGpx(id: track.id)
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("tracks", isDirectory: true)
            .appendingPathComponent(track.id, isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appendingPathComponent(Self.fileName(track))
        try gpx.write(to: file, atomically: true, encoding: .utf8)
        return file
    }

    nonisolated static func fileName(_ track: TrackSummary) -> String {
        let base = track.name ?? Self.date(track.startedMs).replacingOccurrences(of: ":", with: ".")
        let cleaned = base.components(separatedBy: CharacterSet(charactersIn: "/\\:")).joined(separator: "-")
        return "\(cleaned).gpx"
    }

    /// "24.11.2026, 10:05"
    nonisolated static func date(_ ms: Int64) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "de_DE")
        formatter.dateFormat = "dd.MM.yyyy, HH:mm"
        return formatter.string(from: Date(timeIntervalSince1970: Double(ms) / 1000))
    }

    nonisolated static func title(_ track: TrackSummary) -> String {
        track.name ?? date(track.startedMs)
    }
}

/// The recorded tracks, newest first. A tap opens one.
struct TracksList<Header: View>: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var transfer: TransferController
    @ViewBuilder let header: () -> Header

    var body: some View {
        Section {
            SendNewToursButton(transfer: transfer, tracks: tracks.tracks)
            if tracks.tracks.isEmpty {
                Text("Noch keine Tracks")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("tracks-empty")
            }
            ForEach(Array(tracks.tracks.enumerated()), id: \.element.id) { index, track in
                // One row; the state beside the button, so that the tests find it by itself.
                VStack(alignment: .leading, spacing: 4) {
                    Button {
                        tracks.open(track)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(TracksController.title(track))
                                .foregroundStyle(Color.primary)
                            Text(meta(track))
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .accessibilityIdentifier("track-row-\(index + 1)")
                    HStack(spacing: 8) {
                        TransferStatusLabel(transfer: transfer, trackId: track.id)
                        SyncBadge(state: track.sync, trackId: track.id)
                    }
                    .onTapGesture { tracks.open(track) }
                }
            }
        } header: {
            header()
        }
        .onAppear {
            tracks.refresh()
            // Base is asked only about tours that wait for an answer there.
            Task {
                await transfer.refreshNow()
                await transfer.listOpened()
            }
        }
    }

    private func meta(_ track: TrackSummary) -> String {
        var parts = [Activity.name(track.activity)]
        if track.name != nil { parts.append(TracksController.date(track.startedMs)) }
        parts.append(Format.distance(track.distanceM))
        if let ascent = track.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        return parts.joined(separator: " · ")
    }
}

/// The sign of a tour's or a route's synchronisation, as in Base; none without
/// an account (and for flights, which are not synchronised yet).
struct SyncBadge: View {
    /// `TrackSummary.sync` or `SavedRoute.sync`.
    let state: String
    let trackId: String

    var body: some View {
        if let symbol = Self.symbol(state) {
            Image(systemName: symbol)
                .font(.footnote)
                .foregroundStyle(state == "error" ? Color.orange : Color.secondary)
                .accessibilityLabel(Self.label(state))
                .accessibilityIdentifier("sync-badge-\(trackId)")
        }
    }

    static func symbol(_ state: String) -> String? {
        switch state {
        case "synced": return "checkmark.icloud"
        case "waiting": return "arrow.up.circle"
        case "incomplete": return "icloud.and.arrow.down"
        case "error": return "exclamationmark.icloud"
        default: return nil
        }
    }

    static func label(_ state: String) -> String {
        switch state {
        case "synced": return "Am Server"
        case "waiting": return "Wird hochgeladen"
        case "incomplete": return "Dateien noch nicht vollständig"
        default: return "Abgleich fehlgeschlagen – siehe Konto"
        }
    }
}
