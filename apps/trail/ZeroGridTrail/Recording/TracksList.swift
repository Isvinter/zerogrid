import Combine
import SwiftUI

/// The recorded tracks: the list, and the one being looked at, which the map shows.
@MainActor
final class TracksController: ObservableObject {
    @Published private(set) var tracks: [TrackSummary] = []
    /// The track being looked at, with the GPX file to share.
    @Published private(set) var selected: TrackView? {
        didSet { keepChoice(from: oldValue) }
    }
    @Published private(set) var shareFile: URL?
    /// "Tour exportieren": the package is being built.
    @Published private(set) var exporting = false
    /// The built package, while the share sheet shows it.
    @Published private(set) var exportFile: URL?
    @Published var message: String?
    /// "Wegpunkte setzen" is off: sections can be chosen and changed. The app tells the mode
    /// right after the start, when the switch is off.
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
    /// "Auswählen" in the open tour: a tap on a photo chooses it instead of opening it.
    @Published private(set) var choosingPhotos = false
    /// The photos of the open tour chosen to be deleted.
    @Published private(set) var chosenPhotos: Set<String> = []
    /// "3 löschen" was tapped: the question shows before the chosen photos go.
    @Published var confirmDeletePhotos = false
    /// The speech recognition was refused: the hint says where to allow it.
    @Published var blocked: MediaPermission?
    /// "Zählt in meiner Statistik" as the finger set it, while the core stores it for this tour.
    @Published private var wantedCounts: (track: String, on: Bool)?
    /// "Zusatzgewicht" of the open tour in kg, as typed; filled from the tour when it is opened or read again,
    /// but not while it is typed into, a store runs or its error stands.
    @Published var loadText = ""
    /// The text below "Zusatzgewicht": what to type or the range, never the input.
    @Published private(set) var loadError: String?
    /// Turns voice notes into text, on the device only.
    var transcriber: Transcribing = SystemTranscriber()
    var permissions: PermissionAsking = SystemPermissions()
    static let noOnDeviceMessage = "Umwandeln geht für Deutsch auf diesem iPhone nur mit Netz. Das Audio bleibt."
    /// A row was tapped while "Wegpunkte setzen" is on: it is to go off.
    var onWantsEditing: (() -> Void)?
    /// A section was chosen: a chosen leg of the route goes.
    var onSectionChosen: (() -> Void)?
    /// A track is opened; the map is fitted to it.
    var onOpen: (() -> Void)?
    /// The tracks or what Base gets of them changed (recorded, renamed, sections, photos, notes, deleted).
    var onChanged: (() -> Void)?
    /// A tour taken over counts in the statistics now, or no longer.
    var onCountsChanged: (() -> Void)?
    /// "Körperdaten fehlen" was tapped: the settings open on "Körperdaten".
    var onWantsBody: (() -> Void)?
    /// Stores whether a tour taken over counts in the statistics, and reads what the core
    /// has then; not on the main thread.
    var storeCounts: @Sendable (_ id: String, _ on: Bool) -> (stored: Result<Void, Error>, counts: Bool?)
    /// Stores the extra load of a tour in grams (`nil`: none) and gives its energy anew; not on the main thread.
    var storeLoad: @Sendable (_ id: String, _ grams: UInt32?) throws -> TourEnergyInfo
    /// Builds the package of a tour at a path; slow for a long tour, so off the main thread.
    var buildTour: @Sendable (_ id: String, _ path: String, _ utcOffsetMin: Int32) throws -> Void
    /// Deletes one chosen photo and Trail's copy of its file; replaced in the tests.
    var deleteMedia: (String) throws -> Void

    private let core: CoreApp
    private let overlay: TrackOverlay?
    private var watch: AnyCancellable?
    private var bodyWatch: AnyCancellable?
    /// Keeps the taps on "Zählt in meiner Statistik" in their order.
    private let countsQueue = DispatchQueue(label: "de.zeibig.zerogrid.trail.counts", qos: .userInitiated)
    /// Counts those taps: only the answer to the last one ends the waiting.
    private var countsCalls = 0
    /// Keeps the stores of "Zusatzgewicht" in their order.
    private let loadQueue = DispatchQueue(label: "de.zeibig.zerogrid.trail.load", qos: .userInitiated)
    /// Counts what was done with "Zusatzgewicht" (stored, refused, another tour opened): only the answer to
    /// the latest store sets the field and its error.
    private var loadCommits = 0
    /// Stores of "Zusatzgewicht" that have not answered yet.
    private var loadsRunning = 0
    /// The extra load sent last and its tour: a value typed back to it while it is stored needs no call.
    private var sentLoad: (track: String, grams: UInt32?)?
    /// "Zusatzgewicht" has the keyboard: what is typed stays when the tour is read again.
    private(set) var loadTyping = false

    /// `bodyChanges`: the body data changed (on this device or by a sync round), on the main thread.
    init(
        core: CoreApp, overlay: TrackOverlay?, recordingChanges: AnyPublisher<RecordingInfo, Never>,
        bodyChanges: AnyPublisher<Void, Never> = Empty<Void, Never>().eraseToAnyPublisher()
    ) {
        self.core = core
        self.overlay = overlay
        storeCounts = { [core] id, on in
            let stored = Result { try core.setTrackCounts(id: id, counts: on) }
            return (stored, (try? core.trackDetail(id: id))?.summary.counts)
        }
        storeLoad = { [core] id, grams in try core.setTrackExtraLoad(id: id, grams: grams) }
        buildTour = { [core] id, path, offset in try core.exportTour(id: id, path: path, utcOffsetMin: offset) }
        deleteMedia = { [core] id in try core.deleteMedia(id: id) }
        // A finished recording is a new track; its sections are no longer chosen.
        watch = recordingChanges.map(\.phase).removeDuplicates().filter { $0 == "idle" }.sink { [weak self] _ in
            guard let self else { return }
            if case .recording = self.selectedSection { self.select(nil) }
            self.refresh()
        }
        // Other body data: the energy of the open tour is another.
        bodyWatch = bodyChanges.sink { [weak self] in self?.energyChanged() }
    }

    func refresh() {
        do {
            try read()
        } catch {
            message = Self.unreadable(error)
        }
    }

    /// As `refresh()`, for a page that shows the failure itself.
    func read() throws {
        tracks = try core.listTracks().sorted { $0.startedMs > $1.startedMs }
        onChanged?()
    }

    static func unreadable(_ error: Error) -> String {
        "Die Tracks konnten nicht gelesen werden: \(describe(error))"
    }

    func open(_ track: TrackSummary) {
        // What is being typed into the tour open so far goes to that tour.
        loadFieldGone()
        do {
            let view = try core.trackDetail(id: track.id)
            selected = view
            startLoad(view)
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

    /// Opens the tour of the list with this id, as `open(_:)`; the list is
    /// read again first if it does not hold it. Without it a notice, and false.
    @discardableResult
    func open(id: String) -> Bool {
        if !tracks.contains(where: { $0.id == id }) { refresh() }
        guard let track = tracks.first(where: { $0.id == id }) else {
            message = "Diese Tour ist nicht mehr da."
            return false
        }
        open(track)
        return true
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
    /// iPhone): the list is read again; a tour that is gone closes, one that stays is read again.
    func accountChanged() {
        refresh()
        if let open = selected, !tracks.contains(where: { $0.id == open.summary.id }) { close() }
        // A tour that stays counts with the body data of the account now.
        energyChanged()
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
        fillLoad()
    }

    /// The energy of the open tour may be another (body data changed, or a recompute pass gave its
    /// sections new values): the tour is read again, the map stays as it is if its lines are the same, a
    /// chosen section stays, and what is typed into "Zusatzgewicht" stays.
    func energyChanged() {
        guard let open = selected, let view = try? core.trackDetail(id: open.summary.id) else { return }
        reloaded(view, before: open)
    }

    /// From the detail: another activity for one section, not a rest.
    func setSectionActivity(index: Int, activity: String) {
        guard let track = selected, index >= 0 else { return }
        do {
            let view = try core.setSectionActivity(id: track.summary.id, index: UInt32(index), activity: activity)
            selected = view
            fillLoad()
            overlay?.setTrackRests(Self.rests(view))
            shareFile = try gpx(for: view)
            refresh()
        } catch CoreError.Failed(let code, _) where code == "not_fetched_yet" {
            message = "Die Sportart lässt sich ändern, sobald die Tour vollständig abgeglichen ist."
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

    /// Sections can be changed or not ("Wegpunkte setzen" off or on); not, the choice goes.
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
        // What is being typed into "Zusatzgewicht" is stored, not lost.
        loadFieldGone()
        if case .track = selectedSection { select(nil) }
        selected = nil
        startLoad(nil)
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

    /// Whether the tour looked at counts in the statistics; at once what the finger wants.
    var countsInStats: Bool {
        guard let track = selected?.summary else { return false }
        if let wanted = wantedCounts, wanted.track == track.id { return wanted.on }
        return track.counts
    }

    func setCountsInStats(_ on: Bool) {
        guard let id = selected?.summary.id else { return }
        wantedCounts = (id, on)
        countsCalls += 1
        let call = countsCalls
        let store = storeCounts
        countsQueue.async {
            let (stored, counts) = store(id, on)
            DispatchQueue.main.async {
                if call == self.countsCalls { self.wantedCounts = nil }
                // What the core says, also after a failure.
                if let counts, self.selected?.summary.id == id { self.selected?.summary.counts = counts }
                self.refresh()
                if case .failure(let error) = stored {
                    self.message = "Die Einstellung konnte nicht gespeichert werden: \(describe(error))"
                }
                self.onCountsChanged?()
            }
        }
    }

    // MARK: Extra load

    /// Invalid input in "Zusatzgewicht", as in the question after a recording.
    static let loadInvalid = "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5."

    /// The field "Zusatzgewicht" got the keyboard, or lost it ("Fertig" or elsewhere): then it is stored.
    func loadFocus(_ on: Bool) {
        loadTyping = on
        if !on { commitLoad() }
    }

    /// The field "Zusatzgewicht" goes while it has the keyboard (the page of the tour is hidden or closed,
    /// another tour opens), where its losing the focus may not be told: what was typed is stored as on
    /// "Fertig". Nothing happens if it was not typed into.
    func loadFieldGone() {
        guard loadTyping else { return }
        loadFocus(false)
    }

    /// A store of "Zusatzgewicht" has not answered yet.
    var loadStoring: Bool { loadsRunning > 0 }

    /// Stores "Zusatzgewicht" of the open tour, off the main thread and in order; the core's answer is the
    /// energy of the tour. Not a number: the hint, nothing sent. Unchanged: no call. Refused or failed: the
    /// text below the field; what was typed stays.
    func commitLoad() {
        guard let track = selected, track.energy.asksLoad else { return }
        let id = track.summary.id
        guard case .value(let typed) = BodyInput.loadGrams(loadText) else {
            loadCommits += 1
            loadError = Self.loadInvalid
            return
        }
        // 0 is no load, as the core has it.
        let grams = typed.flatMap { $0 > 0 ? $0 : nil }
        var known = track.energy.extraLoadG.flatMap { $0 > 0 ? $0 : nil }
        if loadStoring, let sent = sentLoad, sent.track == id { known = sent.grams }
        guard grams != known else {
            if loadError != nil {
                loadCommits += 1
                loadError = nil
            }
            return
        }
        loadCommits += 1
        let commit = loadCommits
        loadError = nil
        loadsRunning += 1
        sentLoad = (id, grams)
        let store = storeLoad
        loadQueue.async {
            let result = Result { try store(id, grams) }
            DispatchQueue.main.async {
                self.loadsRunning -= 1
                // Another tour opened meanwhile: nothing of this answer shows.
                guard self.selected?.summary.id == id else { return }
                let latest = commit == self.loadCommits
                switch result {
                case .success(let energy):
                    // Read anew rather than the answer: body data changed while it ran count too. The field
                    // shows what the core holds, unless it is typed into or a newer store runs.
                    if let open = self.selected, let view = try? self.core.trackDetail(id: id) {
                        self.reloaded(view, before: open)
                    } else {
                        self.selected?.energy = energy
                        self.fillLoad()
                    }
                    // The list shows that the tour waits for the server.
                    self.refresh()
                case .failure(let error):
                    if latest { self.loadError = EnergyTexts.error(error) }
                }
            }
        }
    }

    /// A tour opened (or none): its extra load into the field, no error, no answer of before.
    private func startLoad(_ view: TrackView?) {
        loadCommits += 1
        loadTyping = false
        loadError = nil
        loadText = BodyInput.loadText(view?.energy.extraLoadG)
    }

    /// The tour was read again: its extra load into the field, unless the field is typed into, a store
    /// runs or the error of the last input stands (that input stays to be corrected).
    private func fillLoad() {
        guard !loadTyping, !loadStoring, loadError == nil else { return }
        loadText = BodyInput.loadText(selected?.energy.extraLoadG)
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

    /// Whether the tour of a photo or note has an account (`sync` not empty):
    /// deleting it goes to every device of the account.
    func withAccount(media id: String) -> Bool {
        guard let track = find(id)?.1 else { return false }
        let view = [selected, recordingView].compactMap { $0 }.first { $0.summary.id == track }
        return !(view?.summary.sync.isEmpty ?? true)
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

    // MARK: Choosing photos

    /// The photos of the open tour, over all its sections.
    private var photosOfTour: Set<String> {
        Set(selected?.media.filter { $0.kind == "photo" }.map(\.id) ?? [])
    }

    /// "Auswählen": nothing is chosen yet.
    func startChoosing() {
        guard selected != nil else { return }
        chosenPhotos = []
        confirmDeletePhotos = false
        choosingPhotos = true
    }

    /// A tap on a photo of the open tour while choosing: chosen, or no longer.
    func toggle(photo id: String) {
        guard choosingPhotos, photosOfTour.contains(id) else { return }
        if chosenPhotos.contains(id) {
            chosenPhotos.remove(id)
        } else {
            chosenPhotos.insert(id)
        }
    }

    /// "Fertig", after deleting, and with the tour closed or another opened.
    func endChoosing() {
        choosingPhotos = false
        chosenPhotos = []
        confirmDeletePhotos = false
    }

    /// "3 löschen": the question, unless none of the chosen photos is left.
    func askDeleteChosen() {
        dropGonePhotos()
        confirmDeletePhotos = !chosenPhotos.isEmpty
    }

    /// The question was answered with "Löschen": each chosen photo that is still in
    /// the tour goes, with Trail's copy of its file (never the picture in the library);
    /// the tour is read once afterwards. Those that fail stay, and a notice counts them.
    func deleteChosen() {
        dropGonePhotos()
        let ids = chosenPhotos
        let track = selected?.summary.id
        endChoosing()
        guard let track, !ids.isEmpty else { return }
        var failed = 0
        for id in ids {
            do {
                try deleteMedia(id)
            } catch {
                failed += 1
            }
        }
        mediaChanged(track: track)
        if failed > 0 { message = PhotoTexts.failed(failed) }
    }

    /// Chosen photos no longer in the open tour (deleted elsewhere) are no longer chosen.
    private func dropGonePhotos() {
        let kept = chosenPhotos.intersection(photosOfTour)
        if kept != chosenPhotos { chosenPhotos = kept }
        if kept.isEmpty { confirmDeletePhotos = false }
    }

    /// The open tour was read again, closed or replaced by another: the choice
    /// keeps only what is still in it, or ends with another tour or none.
    private func keepChoice(from old: TrackView?) {
        guard choosingPhotos else { return }
        guard let id = selected?.summary.id, id == old?.summary.id else {
            endChoosing()
            return
        }
        dropGonePhotos()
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
