import Combine
import Foundation
import Network

/// German texts of the synchronisation, the same as in Base ("iPhone" for
/// "Rechner"). Counts of 1 take the singular; parts of 0 are left out.
enum SyncTexts {
    static let now = "Jetzt abgleichen"
    static let never = "Noch nicht abgeglichen"
    static let running = "Abgleich läuft …"
    static let mobileData = "Fotos und Sprachnotizen auch über Mobilfunk übertragen"
    static let deletedElsewhere = "Diese Tour wurde auf einem anderen Gerät gelöscht."
    static let routeChangedElsewhere =
        "Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue Route an."
    static let routeDeletedElsewhere = "Diese Route wurde auf einem anderen Gerät gelöscht."
    static let routeSavedAsNew =
        "Diese Route wurde auf einem anderen Gerät geändert. Deine Fassung ist als neue Route gespeichert."
    static let routeSavedAfterDelete =
        "Diese Route wurde auf einem anderen Gerät gelöscht. Deine Fassung ist als neue Route gespeichert."
    static let trackFetching = "Track wird geholt …"
    static let loadNow = "Jetzt laden"
    static let photoNotUploaded = "Foto noch nicht hochgeladen"
    static let voiceNotUploaded = "Sprachnotiz noch nicht hochgeladen"
    static let fileMissing = "Datei fehlt auf diesem iPhone"

    /// The first line: what the synchronisation does or what went wrong, else when it last went well.
    static func status(_ status: SyncInfo, now: Date = Date()) -> String {
        if status.phase == "running" { return running }
        if !status.problem.isEmpty { return problem(status.problem) }
        guard let ok = status.lastOkMs else { return never }
        return "✓ abgeglichen \(relativeTime(ok, now: now))"
    }

    /// Whether the first line names a problem.
    static func isProblem(_ status: SyncInfo) -> Bool {
        status.phase != "running" && !status.problem.isEmpty
    }

    static func problem(_ code: String) -> String {
        switch code {
        case "unreachable": return "Server nicht erreichbar – nächster Versuch von selbst"
        case "not_a_server": return "Unter dieser Adresse antwortet kein ZeroGrid-Server"
        case "no_sync", "unsupported": return "Der Server ist zu alt für den Abgleich. Bitte den Server aktualisieren."
        case "no_server_address": return "Keine Serveradresse eingestellt"
        case "other_server": return "Dieses Konto gehört zu einem anderen Server. Kein Abgleich."
        case "signed_out": return "Dieses Gerät wurde am Server abgemeldet. Bitte neu anmelden."
        case "disabled": return "Dieses Konto ist gesperrt."
        case "clock": return "Bitte Datum und Uhrzeit des Geräts prüfen"
        case "server_full": return "Der Server hat keinen Platz mehr"
        case "device_full": return "Auf diesem iPhone ist kein Platz mehr"
        default: return "Abgleich fehlgeschlagen"
        }
    }

    /// The second line: what is still to be done; empty if nothing is.
    static func backlog(_ status: SyncInfo) -> String {
        var parts: [String] = []
        if status.entries > 0 {
            parts.append(
                status.entries == 1 ? "1 Änderung wird hochgeladen" : "\(status.entries) Änderungen werden hochgeladen")
        }
        if status.uploads > 0 {
            parts.append(status.uploads == 1 ? "1 Datei wird hochgeladen" : "\(status.uploads) Dateien werden hochgeladen")
        }
        if status.downloads > 0 {
            parts.append(
                status.downloads == 1 ? "1 Datei wird noch geholt" : "\(status.downloads) Dateien werden noch geholt")
        }
        if status.elsewhere > 0 {
            parts.append(
                status.elsewhere == 1
                    ? "1 Datei fehlt noch (auf einem anderen Gerät noch nicht hochgeladen)"
                    : "\(status.elsewhere) Dateien fehlen noch (auf einem anderen Gerät noch nicht hochgeladen)")
        }
        if status.problems > 0 {
            parts.append(
                status.problems == 1
                    ? "1 Eintrag mit Problem – „Jetzt abgleichen“ versucht es erneut"
                    : "\(status.problems) Einträge mit Problem – „Jetzt abgleichen“ versucht es erneut")
        }
        return parts.joined(separator: " · ")
    }

    /// Photos and voice notes that wait for Wi-Fi; empty if none do.
    static func heldBack(_ count: UInt64) -> String {
        switch count {
        case 0: return ""
        case 1: return "1 Foto oder Sprachnotiz wartet auf WLAN"
        default: return "\(count) Fotos und Sprachnotizen warten auf WLAN"
        }
    }

    /// „Noch nicht am Server: 2 Touren, 1 Foto oder Notiz. Das geht dabei verloren.“;
    /// empty if everything is at the server.
    static func unsynced(_ unsynced: UnsyncedInfo) -> String {
        var parts: [String] = []
        if unsynced.tours > 0 { parts.append(unsynced.tours == 1 ? "1 Tour" : "\(unsynced.tours) Touren") }
        if unsynced.media > 0 {
            parts.append(unsynced.media == 1 ? "1 Foto oder Notiz" : "\(unsynced.media) Fotos und Notizen")
        }
        if unsynced.routes > 0 { parts.append(unsynced.routes == 1 ? "1 Route" : "\(unsynced.routes) Routen") }
        if unsynced.gear > 0 { parts.append(unsynced.gear == 1 ? "1 Gegenstand" : "\(unsynced.gear) Gegenstände") }
        if unsynced.modules > 0 { parts.append(unsynced.modules == 1 ? "1 Modul" : "\(unsynced.modules) Module") }
        if unsynced.lists > 0 { parts.append(unsynced.lists == 1 ? "1 Packliste" : "\(unsynced.lists) Packlisten") }
        if unsynced.messages > 0 {
            parts.append(unsynced.messages == 1 ? "1 Nachricht" : "\(unsynced.messages) Nachrichten")
        }
        let body = "Die Körperdaten auf diesem iPhone liegen nicht sicher lesbar am Server und gehen dabei verloren."
        guard !parts.isEmpty else { return unsynced.body ? body : "" }
        let lost = "Noch nicht am Server: \(parts.joined(separator: ", ")). Das geht dabei verloren."
        return unsynced.body ? "\(lost) \(body)" : lost
    }

    /// "gerade eben", "vor 5 Minuten", "vor 1 Stunde", "gestern", "vor 3 Tagen".
    static func relativeTime(_ ms: Int64, now: Date, calendar: Calendar = .current) -> String {
        let then = Date(timeIntervalSince1970: Double(ms) / 1000)
        let minutes = Int(max(0, now.timeIntervalSince(then)) / 60)
        if minutes < 1 { return "gerade eben" }
        if minutes < 60 { return minutes == 1 ? "vor 1 Minute" : "vor \(minutes) Minuten" }
        let days = calendar.dateComponents(
            [.day], from: calendar.startOfDay(for: then), to: calendar.startOfDay(for: now)
        ).day ?? 0
        let hours = minutes / 60
        if days == 0 { return hours == 1 ? "vor 1 Stunde" : "vor \(hours) Stunden" }
        if days == 1 { return "gestern" }
        return "vor \(days) Tagen"
    }
}

/// The synchronisation of the tours and routes with the server, as Trail sees it: its
/// status, the network, and what starts and stops the rounds. The core runs
/// the rounds by itself; this tells it when the app is in the foreground and
/// whether the network is free of charge, and hands on what it reports.
@MainActor
final class SyncController: ObservableObject {
    /// As the core told it last; nil only if it could not be read.
    @Published private(set) var status: SyncInfo?
    /// "Fotos und Sprachnotizen auch über Mobilfunk übertragen".
    @Published private(set) var mobileData = false
    /// "Bilder in voller Auflösung senden", as `readFullPictures` read it last.
    @Published private(set) var fullPictures = false
    /// Whether the network is free of charge (Wi-Fi); nil until the monitor reported it once.
    @Published private(set) var unmetered: Bool?
    /// Whether there is a network at all; nil until the monitor reported it once.
    @Published private(set) var connected: Bool?
    /// Photos and voice notes for which "Jetzt laden" was tapped; dropped
    /// when a round ends, so that one that failed offers the button again.
    @Published private(set) var requested: Set<String> = []
    @Published var error: String?

    /// A round took these tours from the server (changed, new, deleted, or files arrived).
    var onToursChanged: (([String]) -> Void)?
    /// A round took these routes from the server (changed, new, deleted, or their plan arrived).
    var onRoutesChanged: (([String]) -> Void)?
    /// A status that is not of a running round: a round ended, or the state changed.
    var onSettled: (() -> Void)?
    /// A round took gear, packing modules or packing lists from the server.
    var onPackChanged: (() -> Void)?
    /// A round took messages or contacts, or the server refused one of one's own messages.
    var onMessagesChanged: (() -> Void)?

    private let core: CoreApp
    /// For the calls that must not run on the main thread, in the order they were asked for.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.sync-settings", qos: .userInitiated)
    /// Counts the calls about `fullPictures`: an answer older than the newest is dropped.
    private var fullPicturesCalls = 0
    private let monitor = NWPathMonitor()
    private var watches: Set<AnyCancellable> = []
    /// The app is in the foreground.
    private var foreground = false
    /// `syncResume` was called since the app came to the foreground.
    private var resumed = false
    /// Own messages and their files may still go up after the app left the foreground.
    private let grace: SyncGrace

    init(
        core: CoreApp, changes: AnyPublisher<SyncInfo, Never>, tours: AnyPublisher<[String], Never>,
        routes: AnyPublisher<[String], Never>, pack: AnyPublisher<Void, Never>,
        messages: AnyPublisher<Void, Never>, background: BackgroundTime
    ) {
        self.core = core
        grace = SyncGrace(
            background: background,
            pending: { answer in
                DispatchQueue.global(qos: .userInitiated).async {
                    let messages = (try? core.accountUnsynced().messages) ?? 0
                    let canGoUp = (try? core.syncStatus()).map { SyncGrace.canGoUp(messages: messages, $0) } ?? false
                    DispatchQueue.main.async { answer(canGoUp) }
                }
            },
            pause: { core.syncPause() },
            // Longer than the core takes from the end of one round to the next that is due.
            wait: { over in DispatchQueue.main.asyncAfter(deadline: .now() + 2) { over() } })
        status = try? core.syncStatus()
        mobileData = (try? core.syncMobileData()) ?? false
        // All come on the main thread, later than the listener's call.
        changes.sink { [weak self] status in self?.told(status) }.store(in: &watches)
        tours.sink { [weak self] ids in self?.onToursChanged?(ids) }.store(in: &watches)
        routes.sink { [weak self] ids in self?.onRoutesChanged?(ids) }.store(in: &watches)
        pack.sink { [weak self] _ in self?.onPackChanged?() }.store(in: &watches)
        messages.sink { [weak self] _ in self?.onMessagesChanged?() }.store(in: &watches)
        monitor.pathUpdateHandler = { [weak self] path in
            let online = path.status == .satisfied
            let free = online && !path.isExpensive
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.networkChanged(unmetered: free, connected: online) }
            }
        }
        // Runs as long as the app: one controller per app start.
        monitor.start(queue: DispatchQueue(label: "de.zeibig.zerogrid.trail.network"))
    }

    /// Reads the status again, after the account changed.
    func refresh() {
        if let status = try? core.syncStatus() { self.status = status }
        if let on = try? core.syncMobileData() { mobileData = on }
    }

    private func told(_ status: SyncInfo) {
        self.status = status
        grace.told(phase: status.phase)
        guard status.phase != "running" else { return }
        // The round ended: what was fetched is here now; one that failed may be tapped again.
        requested.removeAll()
        onSettled?()
    }

    // MARK: Foreground and network

    /// The app came to the foreground: rounds may run, once the network is known.
    func enteredForeground() {
        foreground = true
        grace.left()
        resumeIfReady()
    }

    /// Attachments are being sent, or no more: until they are stored the core knows nothing of them.
    func sending(_ on: Bool) {
        grace.sending(on)
    }

    /// The app left the foreground: a running round stops at its next step, unless own
    /// messages can still go up; then at the latest when the time iOS grants is over.
    func enteredBackground() {
        foreground = false
        resumed = false
        grace.entered()
    }

    private func networkChanged(unmetered free: Bool, connected online: Bool) {
        connected = online
        guard free != unmetered else { return }
        unmetered = free
        if foreground && !resumed {
            resumeIfReady()
        } else {
            core.syncSetUnmetered(unmetered: free)
        }
    }

    /// No round runs before the core knows whether the network is free of charge.
    private func resumeIfReady() {
        guard foreground, !resumed, let unmetered else { return }
        resumed = true
        core.syncResume(unmetered: unmetered)
    }

    // MARK: Actions

    /// "Jetzt abgleichen".
    func syncNow() {
        core.syncNow()
    }

    func setMobileData(_ on: Bool) {
        do {
            try core.setSyncMobileData(on: on)
            mobileData = on
        } catch {
            self.error = "Die Einstellung konnte nicht gespeichert werden: \(describe(error))"
        }
    }

    func readFullPictures() {
        callFullPictures(set: nil)
    }

    /// The switch follows the finger at once, and the core's answer after that.
    func setFullPictures(_ on: Bool) {
        fullPictures = on
        callFullPictures(set: on)
    }

    private func callFullPictures(set on: Bool?) {
        fullPicturesCalls += 1
        let call = fullPicturesCalls
        let core = core
        queue.async {
            let stored = Result { try on.map { try core.messageSetFullPictures(on: $0) } }
            let now = try? core.messageFullPictures()
            DispatchQueue.main.async {
                if case .failure(let error) = stored {
                    self.error = "Die Einstellung konnte nicht gespeichert werden: \(describe(error))"
                }
                guard call == self.fullPicturesCalls, let now else { return }
                self.fullPictures = now
            }
        }
    }

    /// Photos and voice notes wait for Wi-Fi: on mobile data with the switch off.
    var waitsForWifi: Bool { connected == true && unmetered == false && !mobileData }

    /// Whether a photo or voice note at the server waits for "Jetzt laden":
    /// on mobile data with the switch off, until it was tapped. Without any
    /// network there is nothing to tap.
    func waitsForTap(_ item: MediaItem) -> Bool {
        ["on_demand", "fetching"].contains(item.fileState) && waitsForWifi && !requested.contains(item.id)
    }

    /// "Jetzt laden": fetched also over mobile data. An item gone meanwhile is
    /// shown no more after the next reading of its tour.
    func fetchNow(_ item: MediaItem) {
        guard (try? core.syncFetchMedia(id: item.id)) != nil else { return }
        requested.insert(item.id)
    }
}
