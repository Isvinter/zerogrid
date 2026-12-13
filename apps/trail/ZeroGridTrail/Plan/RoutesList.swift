import SwiftUI

/// "MTB + Wandern": the names of the profiles, each once, in order.
func profileNames(_ profiles: [String]) -> String {
    var seen: [String] = []
    for profile in profiles where !seen.contains(profile) {
        seen.append(profile)
    }
    return seen.map(PlanTexts.profile).joined(separator: " + ")
}

/// The buttons that store the planned route. Both ask for the name first.
struct SaveButtons: View {
    @ObservedObject var plan: PlanController
    /// Whether the dialog stores a new route, while it is open.
    @State private var savingAsNew: Bool?
    @State private var name = ""

    var body: some View {
        VStack(spacing: 8) {
            Button {
                name = plan.loaded?.name ?? plan.defaultName
                savingAsNew = false
            } label: {
                Text("Speichern")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle(.primary))
            .accessibilityIdentifier("route-save")
            Button {
                name = plan.defaultName
                savingAsNew = true
            } label: {
                Text("Als neue Route speichern")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("route-save-new")
        }
        // Not while another route is about to be shown or a round of the loaded one is handled.
        .disabled(plan.plan == nil || plan.planning || plan.replacing || plan.handlingRound)
        .alert(
            savingAsNew == true ? "Als neue Route speichern" : "Route speichern",
            isPresented: Binding(get: { savingAsNew != nil }, set: { if !$0 { savingAsNew = nil } })
        ) {
            TextField("Name der Route", text: $name)
            Button("Speichern") { plan.save(name: name, asNew: savingAsNew == true) }
            Button("Abbrechen", role: .cancel) {}
        }
    }
}

/// "Routen": the saved routes. A tap opens a row with "Laden", "Packliste",
/// "Umbenennen", "Löschen" and "Senden an …"; swiping and the context menu offer
/// renaming and deleting as well.
struct RoutesTab: View {
    @ObservedObject var plan: PlanController
    /// Tells which row to open (`revealRoute`), and shows "Senden an …".
    @ObservedObject var sheet: SheetModel
    /// Whether an account is on this iPhone, also signed out with its entries kept.
    @ObservedObject var account: AccountController
    /// Opens the list of Base's routes.
    let fromDesktop: () -> Void
    /// Opens the packing list of a route (id, name).
    let openPackList: (_ route: String, _ name: String) -> Void
    /// The row that is open, by the id of its route.
    @State private var expanded: String?
    @State private var renaming: SavedRoute?
    @State private var name = ""

    var body: some View {
        ScrollViewReader { scroll in
            list
                .onAppear { reveal(scroll) }
                .onChange(of: sheet.revealRoute) { _ in reveal(scroll) }
                // A route just taken over may come to the list only now.
                .onChange(of: plan.routes.map(\.id)) { ids in
                    // A route that went (deleted here or elsewhere) leaves no row open.
                    if let open = expanded, !ids.contains(open) { expanded = nil }
                    reveal(scroll)
                }
        }
    }

    /// Opens the row asked for, if its route is in the list, and scrolls to it.
    private func reveal(_ scroll: ScrollViewProxy) {
        guard let id = sheet.takeRevealRoute(among: plan.routes.map(\.id)) else { return }
        expanded = id
        // One turn later: the list has the row and its height then.
        DispatchQueue.main.async {
            withAnimation { scroll.scrollTo(id, anchor: .center) }
        }
    }

    private var list: some View {
        List {
            if plan.routes.isEmpty {
                Text("Noch keine gespeicherten Routen")
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
            }
            ForEach(Array(plan.routes.enumerated()), id: \.element.id) { index, route in
                row(route, number: index + 1)
                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                        Button("Löschen", role: .destructive) { plan.delete(route) }
                        Button("Umbenennen") { rename(route) }
                            .tint(.blue)
                    }
                    .contextMenu {
                        Button("Umbenennen") { rename(route) }
                        Button("Löschen", role: .destructive) { plan.delete(route) }
                    }
            }
            // With an account the routes come by the synchronisation; one taken
            // over from the desktop would go to the server as a change made here.
            if (account.status?.state ?? "no_account") == "no_account" {
                Button(action: fromDesktop) {
                    Text("Route von Base holen")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("routes-from-desktop")
                .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .alert(
            "Route umbenennen",
            isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })
        ) {
            TextField("Name der Route", text: $name)
            Button("Umbenennen") {
                if let renaming { plan.rename(renaming, to: name) }
            }
            Button("Abbrechen", role: .cancel) {}
        }
    }

    private func rename(_ route: SavedRoute) {
        name = route.name
        renaming = route
    }

    private func row(_ route: SavedRoute, number: Int) -> some View {
        ExpandableRow(
            expanded: expanded == route.id,
            toggle: { expanded = expanded == route.id ? nil : route.id },
            identifier: "route-row-\(number)"
        ) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(route.name)
                        .foregroundStyle(ZG.Color.text)
                    Text(meta(route))
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                }
                Spacer(minLength: 0)
                if route.id == plan.loaded?.id {
                    Image(systemName: "checkmark")
                        .accessibilityLabel("geladen")
                }
                SyncBadge(state: route.sync, trackId: route.id)
            }
        } actions: {
            Button("Laden") { plan.load(route) }
                .buttonStyle(ZGButtonStyle(.primary, compact: true))
                .accessibilityIdentifier("route-load-\(number)")
            Button(PackTexts.routeAction) { openPackList(route.id, route.name) }
                .accessibilityIdentifier("route-pack-\(number)")
            Button("Umbenennen") { rename(route) }
                .accessibilityIdentifier("route-rename-\(number)")
            Button("Löschen") { plan.delete(route) }
                .buttonStyle(ZGButtonStyle(.danger, compact: true))
                .accessibilityIdentifier("route-delete-\(number)")
        } below: {
            // The route as it is saved, also while the planner holds changes to it.
            Button { sheet.sendTo = SendWhat(route) } label: {
                Text(MessageTexts.sendTo)
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("route-send-to-\(number)")
        }
    }

    private func meta(_ route: SavedRoute) -> String {
        var parts = [profileNames(route.profile.split(separator: "+").map(String.init)), Format.distance(route.distanceM)]
        if let ascent = route.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        if let from = route.takenFrom { parts.append(MessageTexts.takenFrom(from)) }
        return parts.joined(separator: " · ")
    }
}
