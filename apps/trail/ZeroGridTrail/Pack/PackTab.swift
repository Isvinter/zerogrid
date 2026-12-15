import SwiftUI

/// A page of the packing pages, shown over the sheet.
enum PackPage: String, Identifiable {
    /// The packing list of the route opened in `PackController`.
    case list
    case gear
    case modules

    var id: String { rawValue }
}

/// "Packen": the stored packing lists with how far each is packed, and the
/// ways to the gear and the modules. A list opens from its row here or from
/// "Packliste" at a route in the tab "Routen".
struct PackTab: View {
    @ObservedObject var pack: PackController
    /// Opens the gear or the modules.
    let show: (PackPage) -> Void
    /// Opens the packing list of a route (id, name).
    let openList: (_ route: String, _ name: String) -> Void

    var body: some View {
        List {
            PackMessageLine(pack: pack)
            // Without modules no list has anything in it: what to do first, and the way there below.
            if let overview = pack.overview, overview.modules.isEmpty {
                Text(PackTexts.listIntro)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("pack-intro")
            }
            Section(PackTexts.tabLists) {
                if pack.lists.isEmpty {
                    if pack.overview == nil && pack.loading {
                        ProgressView()
                            .frame(maxWidth: .infinity)
                    } else {
                        Text(PackTexts.listsEmpty)
                            .font(.callout)
                            .foregroundStyle(ZG.Color.muted)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("pack-lists-empty")
                    }
                }
                ForEach(Array(pack.lists.enumerated()), id: \.element.routeId) { index, summary in
                    Button {
                        openList(summary.routeId, summary.routeName)
                    } label: {
                        entry(summary.routeName, value: PackTexts.shortProgress(packed: summary.packed, total: summary.total))
                    }
                    .accessibilityIdentifier("pack-list-\(index + 1)")
                }
            }
            Section {
                Button {
                    show(.gear)
                } label: {
                    entry(PackTexts.gearTitle, value: pack.overview.map { String($0.gear.count) } ?? "")
                }
                .accessibilityIdentifier("pack-open-gear")
                Button {
                    show(.modules)
                } label: {
                    entry(PackTexts.modulesTitle, value: "")
                }
                .accessibilityIdentifier("pack-open-modules")
            }
        }
        .listStyle(.plain)
        .refreshable { await MainActor.run { pack.refresh() } }
        .onAppear { pack.appeared() }
        .onDisappear { pack.disappeared() }
    }

    /// A row that leads somewhere: its name, a value on the right and "›".
    private func entry(_ title: String, value: String) -> some View {
        HStack(spacing: ZG.Space.s2) {
            Text(title)
                .foregroundStyle(ZG.Color.text)
            Spacer(minLength: ZG.Space.s2)
            if !value.isEmpty {
                Text(value)
                    .font(.callout)
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
            }
            Image(systemName: "chevron.right")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(ZG.Color.muted)
        }
        .contentShape(Rectangle())
    }
}

/// The message of the packing pages (an error or a hint) as a line on top of
/// the page in front; a tap lets it go. Not over the map: the pages cover it.
struct PackMessageLine: View {
    @ObservedObject var pack: PackController

    var body: some View {
        if let message = pack.message {
            Button {
                pack.clearMessage()
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: ZG.Space.s2) {
                    Text(message)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.danger)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Image(systemName: "xmark")
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                        .accessibilityHidden(true)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("pack-message")
        }
    }
}

/// Presents the packing pages over the sheet, all from this one place: the
/// list opened from "Routen" and from "Packen" is the same page. The page of a
/// list closes when the controller closes it (route gone, other account);
/// only a route gone is told, once, after the page went.
struct PackPresenter: ViewModifier {
    @ObservedObject var pack: PackController
    @Binding var page: PackPage?
    /// Why the controller closed the page of the list, until it went.
    @State private var closedBy: PackClosed?
    @State private var routeGone = false

    func body(content: Content) -> some View {
        content
            .sheet(item: $page, onDismiss: dismissed) { shown in
                // They only show: a tick is kept at once, editing and adding are pages of their own.
                switch shown {
                case .list: PackListPage(pack: pack).openPage(.look)
                case .gear: GearPage(pack: pack).openPage(.look)
                case .modules: ModulesPage(pack: pack).openPage(.look)
                }
            }
            .onChange(of: pack.closed) { reason in
                guard let reason, page == .list else { return }
                closedBy = reason
                page = nil
            }
            .alert(PackTexts.routeGone, isPresented: $routeGone) {
                Button("OK", role: .cancel) {}
            }
    }

    /// A page went. The list's session ends here also when the user closed it;
    /// the tab then shows its new state. A list opened again before this ran
    /// keeps its new session.
    private func dismissed() {
        let reason = closedBy
        closedBy = nil
        if page != .list, reason != nil || pack.openRoute != nil { pack.closeList() }
        if reason == .routeGone { routeGone = true }
    }
}

/// Which entry a form edits: a new one or the one with this id.
enum PackEdit: Identifiable, Equatable {
    case new
    case entry(String)

    var id: String {
        switch self {
        case .new: return "new"
        case .entry(let id): return "entry-\(id)"
        }
    }

    /// The id of the entry; nil for a new one.
    var entryId: String? {
        switch self {
        case .new: return nil
        case .entry(let id): return id
        }
    }
}

/// An input error shown under its field.
struct PackFieldError: Equatable {
    let field: PackField
    let text: String
}

/// The line of an input error under its field.
struct PackFieldErrorLine: View {
    let error: PackFieldError?
    /// The fields whose errors stand here.
    let fields: [PackField]
    let identifier: String

    var body: some View {
        if let error, fields.contains(error.field) {
            Text(error.text)
                .font(.footnote)
                .foregroundStyle(ZG.Color.danger)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier(identifier)
        }
    }
}

/// The gear of a list grouped by category, in the order of `PackTexts.categories`
/// (Base's `byCategory`); gear of a category this app does not know goes last
/// under its own name. Each piece carries its number from 1 in the order shown.
func packGroups<T>(_ entries: [T], category: (T) -> String) -> [(category: String, entries: [(number: Int, entry: T)])] {
    let known = PackTexts.categories.map { $0.id }
    var unknown: [String] = []
    for entry in entries where !known.contains(category(entry)) && !unknown.contains(category(entry)) {
        unknown.append(category(entry))
    }
    var number = 0
    var groups: [(category: String, entries: [(number: Int, entry: T)])] = []
    for id in known + unknown {
        var numbered: [(number: Int, entry: T)] = []
        for entry in entries where category(entry) == id {
            number += 1
            numbered.append((number, entry))
        }
        if !numbered.isEmpty { groups.append((id, numbered)) }
    }
    return groups
}
