import SwiftUI

/// The regions on the iPhone (switch on and off, update, delete) and those
/// Base offers in the home network or the server offers (load). Where they
/// come from is set under Einstellungen → Verbindungen.
struct RegionsScreen: View {
    @ObservedObject var regions: RegionsController
    @ObservedObject var transfer: TransferController
    @State private var deleting: RegionSummary?

    var body: some View {
        NavigationStack {
            List {
                if let error = regions.error {
                    Text(error)
                        .font(.callout)
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("regions-error")
                        .onTapGesture { regions.error = nil }
                }
                Section("Auf dem iPhone") {
                    if regions.installed.isEmpty {
                        Text("Noch keine Region geladen")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    }
                    ForEach(regions.installed, id: \.id) { region in
                        installedRow(region)
                    }
                }
                Section("Vom Desktop und vom Server") {
                    if regions.source.isEmpty && regions.serverSource.isEmpty {
                        noConnection
                    } else if regions.reading {
                        ProgressView()
                    }
                    if let failure = regions.list?.catalogError {
                        unreachable(failure)
                    }
                    if let failure = regions.serverError {
                        serverUnreachable(failure)
                    }
                    ForEach(regions.offered, id: \.id) { entry in
                        offeredRow(entry)
                    }
                }
            }
            // Only this and opening the screen read the catalog.
            .refreshable { await regions.read() }
            .navigationTitle("Regionen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    OpenSettingsButton { regions.openSettings(nil) }
                        .labelStyle(.iconOnly)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig") { regions.showing = false }
                        .accessibilityIdentifier("regions-done")
                }
            }
        }
        // Over this screen, which is a sheet itself.
        .modifier(SettingsPresenter(regions: regions, transfer: transfer, overRegions: true))
        .onAppear {
            regions.refresh()
        }
        .alert(
            "Region löschen?",
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            presenting: deleting
        ) { region in
            Button("Löschen", role: .destructive) { regions.delete(region.id) }
            Button("Abbrechen", role: .cancel) {}
        } message: { region in
            Text("„\(region.name)“ wird vom iPhone entfernt (\(Format.bytes(region.bytes))). "
                + "Vom Desktop oder vom Server lässt sie sich wieder laden.")
        }
    }

    // MARK: On the iPhone

    private func installedRow(_ region: RegionSummary) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(region.name)
                    Text("\(Format.bytes(region.bytes)) · Stand \(Format.regionVersion(region.version))")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Toggle("Aktiv", isOn: Binding(
                    get: { region.enabled }, set: { regions.setEnabled(region.id, $0) }))
                    .labelsHidden()
                    .accessibilityIdentifier("region-enabled-\(region.id)")
                    .accessibilityLabel("\(region.name) aktiv")
            }
            if let download = regions.downloads[region.id] {
                progress(region.id, download)
            } else if regions.updateAvailable(region.id) {
                Button("Aktualisieren") { regions.install(region.id) }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("region-update-\(region.id)")
            }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            // Not with the destructive role: the row stays until the question is answered.
            Button("Löschen") { deleting = region }
                .tint(.red)
        }
        .contextMenu {
            Button("Löschen", role: .destructive) { deleting = region }
        }
    }

    // MARK: From Base and the server

    private var noConnection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Noch keine Verbindung. Einstellungen → Verbindungen.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("regions-no-connection")
            openConnections
        }
    }

    private var openConnections: some View {
        OpenConnectionsButton { regions.openSettings(.connections) }
    }

    private func unreachable(_ failure: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Desktop nicht erreichbar: \(failure)")
                .font(.callout)
                .accessibilityIdentifier("catalog-error")
            Text("Ist die Freigabe in Base eingeschaltet (Einstellungen → Verbindungen), und sind beide Geräte "
                + "im selben WLAN?")
                .font(.footnote)
                .foregroundStyle(.secondary)
            HStack {
                Button("Erneut versuchen") { regions.refresh() }
                    .buttonStyle(ZGButtonStyle())
                    .disabled(regions.reading)
                    .accessibilityIdentifier("catalog-retry")
                openConnections
            }
        }
    }

    private func serverUnreachable(_ failure: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Server nicht erreichbar.")
                .font(.callout)
                .accessibilityIdentifier("server-error")
            Text(failure)
                .font(.footnote)
                .foregroundStyle(.secondary)
            HStack {
                Button("Erneut versuchen") { regions.refresh() }
                    .buttonStyle(ZGButtonStyle())
                    .disabled(regions.reading)
                    .accessibilityIdentifier("server-retry")
                openConnections
            }
        }
    }

    private func offeredRow(_ entry: RegionEntry) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name)
                    Text("\(Format.bytes(entry.size)) · Stand \(Format.regionVersion(entry.version))")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                if regions.downloads[entry.id] == nil {
                    Button("Laden") { regions.install(entry.id) }
                        .buttonStyle(ZGButtonStyle(.primary))
                        .accessibilityIdentifier("region-load-\(entry.id)")
                }
            }
            if let download = regions.downloads[entry.id] {
                progress(entry.id, download)
            }
        }
    }

    /// The bar, the bytes and the button that stops the download.
    private func progress(_ id: String, _ download: RegionsController.Download) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                if download.total > 0 {
                    ProgressView(value: Double(download.done), total: Double(download.total))
                    Text("\(Format.bytes(download.done)) von \(Format.bytes(download.total))")
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                } else {
                    ProgressView()
                }
            }
            Button("Abbrechen") { regions.cancel(id) }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("region-cancel-\(id)")
        }
    }
}
