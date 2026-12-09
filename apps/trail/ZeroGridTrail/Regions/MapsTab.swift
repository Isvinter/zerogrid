import SwiftUI

/// "Karten": the regions on the iPhone (update, hide, delete) and those Base
/// in the home network or the server offers (load). Where they come from is
/// set under Einstellungen → Verbindungen. What a row shows and offers comes
/// from `RegionRow`.
struct MapsTab: View {
    @ObservedObject var regions: RegionsController
    @ObservedObject var sheet: SheetModel
    /// The row that is open, by the id of its region.
    @State private var expanded: String?
    @State private var deleting: RegionSummary?

    var body: some View {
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
                        .foregroundStyle(ZG.Color.muted)
                }
                ForEach(regions.installed, id: \.id) { region in
                    row(
                        id: region.id, name: region.name, facts: facts(region.bytes, region.version),
                        view: RegionRow.installed(
                            enabled: region.enabled, updateAvailable: regions.updateAvailable(region.id),
                            downloading: regions.downloads[region.id] != nil))
                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                        // Not with the destructive role: the row stays until the question is answered.
                        Button("Löschen") { deleting = region }
                            .tint(ZG.Color.danger)
                    }
                    .contextMenu {
                        Button("Löschen", role: .destructive) { deleting = region }
                    }
                }
            }
            Section("Karte laden") {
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
                    row(
                        id: entry.id, name: entry.name, facts: facts(entry.size, entry.version),
                        view: RegionRow.offered(downloading: regions.downloads[entry.id] != nil))
                }
            }
        }
        .listStyle(.plain)
        // Only this and opening the tab read the catalog.
        .refreshable { await regions.read() }
        .onAppear {
            regions.refresh()
        }
        // A region that went from both lists leaves no row open.
        .onChange(of: regions.installed.map(\.id) + regions.offered.map(\.id)) { ids in
            if let open = expanded, !ids.contains(open) { expanded = nil }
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

    // MARK: Rows

    /// "Größe · Stand"
    private func facts(_ bytes: UInt64, _ version: String) -> String {
        "\(Format.bytes(bytes)) · Stand \(Format.regionVersion(version))"
    }

    /// One region: a tap opens its actions; while it loads, the bar, the bytes and
    /// "Abbrechen" stand in the row without opening it.
    private func row(id: String, name: String, facts: String, view: RegionRowView) -> some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            ExpandableRow(
                expanded: expanded == id && !view.actions.isEmpty,
                // A row without actions (while it loads) does not open, not even unseen.
                toggle: {
                    guard !view.actions.isEmpty else { return }
                    expanded = expanded == id ? nil : id
                },
                identifier: "region-row-\(id)"
            ) {
                HStack(spacing: ZG.Space.s2) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(name)
                            .foregroundStyle(ZG.Color.text)
                        Text(facts)
                            .font(.footnote)
                            .monospacedDigit()
                            .foregroundStyle(ZG.Color.muted)
                    }
                    Spacer(minLength: 0)
                    if let mark = view.mark {
                        MarkLabel(mark.text)
                    }
                }
            } actions: {
                ForEach(Array(view.actions.enumerated()), id: \.offset) { entry in
                    button(entry.element, id: id)
                }
            }
            if view.inRow == .cancel, let download = regions.downloads[id] {
                progress(id, download)
            }
        }
    }

    /// The button of an action of the open row; "Laden" and "Aktualisieren" are its main action.
    @ViewBuilder private func button(_ action: RegionAction, id: String) -> some View {
        switch action {
        case .update:
            Button("Aktualisieren") { install(id) }
                .buttonStyle(ZGButtonStyle(.primary, compact: true))
                .accessibilityIdentifier("region-update-\(id)")
        case .hide, .unhide:
            Button(action == .hide ? "Ausblenden" : "Einblenden") { regions.setEnabled(id, action == .unhide) }
                .accessibilityIdentifier("region-hide-\(id)")
        case .delete:
            Button("Löschen") { deleting = regions.installed.first(where: { $0.id == id }) }
                .buttonStyle(ZGButtonStyle(.danger, compact: true))
                .accessibilityIdentifier("region-delete-\(id)")
        case .load:
            Button("Laden") { install(id) }
                .buttonStyle(ZGButtonStyle(.primary, compact: true))
                .accessibilityIdentifier("region-load-\(id)")
        case .cancel:
            // Stands in the row itself, see `progress`.
            EmptyView()
        }
    }

    /// Loads or updates; the row closes and shows the download instead.
    private func install(_ id: String) {
        expanded = nil
        regions.install(id)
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
                        .foregroundStyle(ZG.Color.muted)
                } else {
                    ProgressView()
                }
            }
            Button("Abbrechen") { regions.cancel(id) }
                .buttonStyle(ZGButtonStyle(compact: true))
                .accessibilityIdentifier("region-cancel-\(id)")
        }
    }

    // MARK: No connection

    private var noConnection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Noch keine Verbindung. Einstellungen → Verbindungen.")
                .font(.callout)
                .foregroundStyle(ZG.Color.muted)
                .accessibilityIdentifier("regions-no-connection")
            openConnections
        }
    }

    private var openConnections: some View {
        OpenConnectionsButton { sheet.openSettings(.connections) }
    }

    private func unreachable(_ failure: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Desktop nicht erreichbar: \(failure)")
                .font(.callout)
                .accessibilityIdentifier("catalog-error")
            Text("Ist die Freigabe in Base eingeschaltet (Einstellungen → Verbindungen), und sind beide Geräte "
                + "im selben WLAN?")
                .font(.footnote)
                .foregroundStyle(ZG.Color.muted)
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
                .foregroundStyle(ZG.Color.muted)
            HStack {
                Button("Erneut versuchen") { regions.refresh() }
                    .buttonStyle(ZGButtonStyle())
                    .disabled(regions.reading)
                    .accessibilityIdentifier("server-retry")
                openConnections
            }
        }
    }
}
