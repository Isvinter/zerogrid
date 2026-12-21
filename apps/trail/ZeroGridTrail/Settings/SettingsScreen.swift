import SwiftUI

/// The tab "Einstellungen": an overview of rows, each with what stands there
/// now; a tap opens its page, "‹ Einstellungen" leads back. "Konto" and
/// "Verbindungen" on top, the same place as in Sky and Base, then what belongs
/// to this app only. The path lives in `SheetModel`, so that a way from
/// elsewhere (`SheetModel.openSettings(_:)`) lands on its page.
struct SettingsScreen: View {
    @ObservedObject var sheet: SheetModel
    @ObservedObject var regions: RegionsController
    @ObservedObject var transfer: TransferController
    /// Not observed here, like `recording` and `trip`: their rows and pages observe them.
    let map: MapController
    let recording: RecordingController
    let trip: TripController
    /// The profiles of the planner, for "Wegewahl".
    let profiles: [ProfileChoice]
    let presets: RoutePresets
    /// The body data; its row and page observe it.
    let bodyData: BodyController

    var body: some View {
        NavigationStack(path: $sheet.settingsPath) {
            List {
                Section {
                    AccountEntry(account: regions.account, hasServer: !regions.serverSource.isEmpty)
                    // Below the account, not on its page: on a device that never had one the body data count
                    // without it too.
                    BodyRow(controller: bodyData)
                    NavigationLink(value: SettingsPage.connections) {
                        SettingsRow(
                            symbol: "antenna.radiowaves.left.and.right", title: "Verbindungen",
                            value: connectionsValue)
                    }
                    .accessibilityIdentifier("settings-connections")
                }
                Section("Diese App") {
                    MapLookRow(map: map)
                    RoutePresetsRow(profiles: profiles, presets: presets)
                    NavigationRow()
                    RecordingRow(recording: recording)
                    TripTilesRow(trip: trip)
                }
                Section {
                    NavigationLink(value: SettingsPage.about) {
                        SettingsRow(symbol: "info.circle", title: "Über ZeroGrid", value: AboutPage.version)
                    }
                    .accessibilityIdentifier("settings-about")
                }
            }
            .listStyle(.plain)
            .navigationTitle("Einstellungen")
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: SettingsPage.self) { page in
                switch page {
                case .account:
                    AccountView(account: regions.account, scanner: scanner)
                case .body:
                    BodyPage(body: bodyData)
                case .connections:
                    ConnectionsView(regions: regions, transfer: transfer, scanner: scanner)
                case .mapLook:
                    MapLookPage(controller: map)
                case .routePresets:
                    RoutePresetsPage(profiles: profiles, presets: presets)
                case .navigation:
                    NavigationPage()
                case .recording:
                    RecordingPage(recording: recording)
                case .tripTiles:
                    TripTilesPage(trip: trip)
                case .about:
                    AboutPage(regions: regions)
                }
            }
        }
        .onAppear {
            regions.refresh()
            regions.account.refresh()
            bodyData.load()
            transfer.refresh()
        }
    }

    /// "● Server  ○ Base", by how the two stand.
    private var connectionsValue: String {
        let server = ConnectionState.server(source: regions.serverSource, error: regions.serverError)
        let base = ConnectionState.base(
            source: regions.source, paired: transfer.base != nil, catalogError: regions.list?.catalogError)
        return "\(server.mark) Server   \(base.mark) Base"
    }

    /// Both pages scan with this: every code of ZeroGrid is taken and goes to its page.
    private var scanner: CodeScanner {
        CodeScanner(
            accept: { [transfer] text in
                BaseCode.classify(text, isPairCode: transfer.isPairCode) == nil ? nil : text
            },
            found: { text in handle(text) })
    }

    private func handle(_ text: String) {
        switch BaseCode.classify(text, isPairCode: transfer.isPairCode) {
        case .pair(let code):
            show(.connections)
            Task {
                await transfer.pair(code)
                // One code for both: the core stored the address of this Base.
                if transfer.base != nil { regions.reloadSources() }
            }
        case .address(let address):
            show(.connections)
            regions.setSource(address)
        case .account(let code):
            show(.account)
            regions.account.scanned(code)
        case nil:
            break
        }
    }

    private func show(_ page: SettingsPage) {
        if sheet.settingsPath != [page] { sheet.settingsPath = [page] }
    }
}

/// "Verbindungen öffnen", where "Karten" has no address or cannot reach one.
struct OpenConnectionsButton: View {
    let action: () -> Void

    var body: some View {
        Button("Verbindungen öffnen", action: action)
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("open-connections")
    }
}

// MARK: The rows of "Diese App"

// Each row observes what it shows by itself, so that the overview does not
// redraw with every fix of the GPS or every second of a trip.

/// "Darstellung": "Sommer · Hell".
private struct MapLookRow: View {
    @ObservedObject var map: MapController

    var body: some View {
        NavigationLink(value: SettingsPage.mapLook) {
            SettingsRow(
                symbol: "map", title: "Darstellung",
                value: "\(map.base == .winter ? "Winter" : "Sommer") · \(map.dark ? "Dunkel" : "Hell")")
        }
        .accessibilityIdentifier("settings-mapLook")
    }
}

/// "Wegewahl": "Standard", or the sports whose preset differs from the core's defaults.
private struct RoutePresetsRow: View {
    let profiles: [ProfileChoice]
    @ObservedObject var presets: RoutePresets

    var body: some View {
        NavigationLink(value: SettingsPage.routePresets) {
            SettingsRow(
                symbol: "slider.horizontal.3", title: "Wegewahl", value: RoutePresets.summary(changed))
        }
        .accessibilityIdentifier("settings-routePresets")
    }

    private var changed: [String] {
        profiles
            .filter { !presets.options(for: $0.profile, specs: $0.options).isEmpty }
            .map { PlanTexts.profile($0.profile) }
    }
}

/// "Navigation": what of the signal, the notification and the speech is on.
private struct NavigationRow: View {
    @AppStorage(DeviationAlert.soundKey) private var deviationSound = true
    @AppStorage(TurnAnnouncer.notificationsKey) private var turnNotifications = false
    @AppStorage(TurnAnnouncer.speechKey) private var turnSpeech = false

    var body: some View {
        NavigationLink(value: SettingsPage.navigation) {
            SettingsRow(symbol: "arrow.triangle.turn.up.right.diamond", title: "Navigation", value: value)
        }
        .accessibilityIdentifier("settings-navigation")
    }

    private var value: String {
        let on = [(deviationSound, "Signalton"), (turnNotifications, "Mitteilung"), (turnSpeech, "Ansage")]
            .filter { $0.0 }
            .map { $0.1 }
        return on.isEmpty ? "Alles aus" : on.joined(separator: " · ")
    }
}

/// "Aufzeichnung": "Rast nach 5 min · 50 m".
private struct RecordingRow: View {
    @ObservedObject var recording: RecordingController

    var body: some View {
        NavigationLink(value: SettingsPage.recording) {
            SettingsRow(
                symbol: "record.circle", title: "Aufzeichnung",
                value: "Rast nach \(recording.restDwellMin) min · \(recording.restRadiusM) m")
        }
        .accessibilityIdentifier("settings-recording")
    }
}

/// "Unterwegs-Daten": the chosen tiles in their order, on one line.
private struct TripTilesRow: View {
    @ObservedObject var trip: TripController

    var body: some View {
        NavigationLink(value: SettingsPage.tripTiles) {
            SettingsRow(
                symbol: "square.grid.3x2", title: "Unterwegs-Daten",
                value: trip.tiles.map(\.title).joined(separator: " · "), valueLines: 1)
        }
        .accessibilityIdentifier("settings-tripTiles")
    }
}
