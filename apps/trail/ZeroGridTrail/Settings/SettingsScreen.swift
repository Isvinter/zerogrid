import SwiftUI

/// The settings: "Konto" and "Verbindungen" on top, the same place as in Sky
/// and Base. The other settings of Trail follow in a later round.
struct SettingsScreen: View {
    @ObservedObject var regions: RegionsController
    @ObservedObject var transfer: TransferController
    @ObservedObject private var account: AccountController
    @State private var path: [SettingsPage]

    /// `start`: the page to open at once; nil for the overview.
    init(regions: RegionsController, transfer: TransferController, start: SettingsPage?) {
        self.regions = regions
        self.transfer = transfer
        _account = ObservedObject(wrappedValue: regions.account)
        _path = State(initialValue: start.map { [$0] } ?? [])
    }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                Section {
                    AccountEntry(account: account, hasServer: !regions.serverSource.isEmpty)
                    NavigationLink(value: SettingsPage.connections) {
                        SettingsRow(
                            symbol: "antenna.radiowaves.left.and.right", title: "Verbindungen",
                            value: connectionsValue)
                    }
                    .accessibilityIdentifier("settings-connections")
                }
            }
            .navigationTitle("Einstellungen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { doneButton }
            .navigationDestination(for: SettingsPage.self) { page in
                // "Fertig" on every page: a pushed page does not show the toolbar of the list.
                Group {
                    switch page {
                    case .account:
                        AccountView(account: account, scanner: scanner)
                    case .connections:
                        ConnectionsView(regions: regions, transfer: transfer, scanner: scanner)
                    case .mapLook, .navigation, .recording, .tripTiles, .about:
                        EmptyView()
                    }
                }
                .toolbar { doneButton }
            }
        }
        .onAppear {
            regions.refresh()
            account.refresh()
            transfer.refresh()
        }
    }

    private var doneButton: some ToolbarContent {
        ToolbarItem(placement: .confirmationAction) {
            Button("Fertig") { regions.showingSettings = false }
                .accessibilityIdentifier("settings-done")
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
            account.scanned(code)
        case nil:
            break
        }
    }

    private func show(_ page: SettingsPage) {
        if path != [page] { path = [page] }
    }
}

/// "Einstellungen", for the bar of "Regionen" and, for now, the end of the sheet.
struct OpenSettingsButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Label("Einstellungen", systemImage: "gearshape")
        }
        .accessibilityIdentifier("open-settings")
    }
}

/// "Verbindungen öffnen", where "Regionen" has no address or cannot reach one.
struct OpenConnectionsButton: View {
    let action: () -> Void

    var body: some View {
        Button("Verbindungen öffnen", action: action)
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("open-connections")
    }
}

/// Shows the settings from the view that is on top: `overRegions` says
/// whether that is the screen "Regionen" (a sheet itself) or what lies below it.
struct SettingsPresenter: ViewModifier {
    @ObservedObject var regions: RegionsController
    @ObservedObject var transfer: TransferController
    let overRegions: Bool

    func body(content: Content) -> some View {
        content.sheet(isPresented: Binding(
            get: { regions.showingSettings && regions.showing == overRegions },
            set: { if !$0 { regions.showingSettings = false } })
        ) {
            SettingsScreen(regions: regions, transfer: transfer, start: regions.settingsPage)
        }
    }
}
