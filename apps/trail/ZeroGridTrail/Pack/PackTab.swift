import SwiftUI

/// A page of the packing pages, shown over the sheet.
enum PackPage: String, Identifiable {
    /// The packing list of the route opened in `PackController`.
    case list
    /// The stored packing lists with how far each is packed; a list opens from there.
    case lists
    case gear
    case modules

    var id: String { rawValue }
}

/// "Packen": the ways to the packing lists, the gear and the modules, each with
/// its number. A list opens from the page "Packlisten" or from "Packliste" at a
/// route in the tab "Routen".
struct PackTab: View {
    @ObservedObject var pack: PackController
    /// Opens the packing lists, the gear or the modules.
    let show: (PackPage) -> Void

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
            Section {
                Button {
                    show(.lists)
                } label: {
                    PackEntryRow(title: PackTexts.tabLists, value: pack.overview == nil ? "" : String(pack.lists.count))
                }
                .accessibilityIdentifier("pack-open-lists")
                Button {
                    show(.gear)
                } label: {
                    PackEntryRow(title: PackTexts.gearTitle, value: pack.overview.map { String($0.gear.count) } ?? "")
                }
                .accessibilityIdentifier("pack-open-gear")
                Button {
                    show(.modules)
                } label: {
                    PackEntryRow(title: PackTexts.modulesTitle, value: pack.overview.map { String($0.modules.count) } ?? "")
                }
                .accessibilityIdentifier("pack-open-modules")
            }
        }
        .listStyle(.plain)
        .refreshable { await MainActor.run { pack.refresh() } }
        .onAppear { pack.appeared() }
        .onDisappear { pack.disappeared() }
    }
}

/// A row that leads somewhere: its name, a value on the right and "›".
struct PackEntryRow: View {
    let title: String
    let value: String

    var body: some View {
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
                .accessibilityHidden(true)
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
/// list opened from "Routen" and from "Packlisten" is the same page. The page of a
/// list closes when the controller closes it (route gone, other account);
/// only a route gone is told, once, after the page went. A list opened from
/// "Packlisten" leads back there when the user closes it, but not when a tapped
/// notice closes it: the conversation opens instead.
struct PackPresenter: ViewModifier {
    @ObservedObject var pack: PackController
    @Binding var page: PackPage?
    @Environment(\.openPages) private var pages
    /// Why the controller closed the page of the list, until it went.
    @State private var closedBy: PackClosed?
    @State private var routeGone = false
    /// The page shown last, which `dismissed` cannot ask the sheet for.
    @State private var shown: PackPage?
    /// The list is opened from the page "Packlisten", which has to go first.
    @State private var fromLists = false
    /// The page to show as soon as the one before went.
    @State private var next: PackPage?
    /// The hop from "Packlisten" to a list on `OpenPages`, between the two pages: a tapped
    /// notice then ends the hop instead of meeting the list coming up.
    @State private var hop: UUID?

    func body(content: Content) -> some View {
        content
            .sheet(item: $page, onDismiss: dismissed) { shown in
                // They only show: a tick is kept at once, editing and adding are pages of their own.
                // Not `openPage(.look)`: a tapped notice closes them through `closeForGood`.
                let look = PackLookPage(close: closeForGood) { appeared(shown) }
                switch shown {
                case .list: PackListPage(pack: pack).modifier(look)
                case .lists: PackListsPage(pack: pack, openList: openFromLists).modifier(look)
                case .gear: GearPage(pack: pack).modifier(look)
                case .modules: ModulesPage(pack: pack).modifier(look)
                }
            }
            .onChange(of: page) { now in
                if let now { shown = now }
            }
            .onChange(of: pack.closed) { reason in
                guard let reason, PackPresenter.closesList(page: page, next: next) else { return }
                closedBy = reason
                // Closed for its reason, a list never leads back, also one that did not come up.
                closeForGood()
            }
            .alert(PackTexts.routeGone, isPresented: $routeGone) {
                Button("OK", role: .cancel) {}
            }
    }

    /// A list of the page "Packlisten" opens: that page goes, then the list comes.
    private func openFromLists(_ route: String, _ name: String) {
        pack.open(route: route, name: name)
        fromLists = true
        next = .list
        if hop == nil, let pages { hop = pages.opened(.look) { closeForGood() } }
        page = nil
    }

    /// A tapped notice closes the page in front, or the hop to a list; or the controller
    /// closes the list. No page comes after it, not "Packlisten" and not the list.
    private func closeForGood() {
        fromLists = false
        // The page before the list is still going: `dismissed` ends the hop once it went.
        let going = next != nil
        next = nil
        page = nil
        // After it, the list may never come up to end the hop: it ends here.
        if !going { endHop() }
    }

    /// The hop is over: the list came up, or it does not come.
    private func endHop() {
        guard let hop else { return }
        self.hop = nil
        pages?.closed(hop)
    }

    /// A page came up. The page before went by then: a reason it was closed for is no
    /// longer due, as with a list closed before it showed, which never went. With the
    /// binding already empty again the page only passes: its reason is still due.
    private func appeared(_ page: PackPage) {
        if page == .list { endHop() }
        if self.page != nil { closedBy = nil }
    }

    /// A page went. The list's session ends here also when the user closed it;
    /// the tab shows its new state. A list opened again before this ran
    /// keeps its new session.
    private func dismissed() {
        if let opening = next {
            next = nil
            page = opening
            return
        }
        endHop()
        let reason = closedBy
        closedBy = nil
        let closing = shown
        let back = closing.flatMap { PackPresenter.after(closing: $0, fromLists: fromLists, reason: reason) }
        // Also when the list was closed for its reason before it showed: the hop is over.
        if closing == .list || reason != nil { fromLists = false }
        if page != .list, reason != nil || pack.openRoute != nil { pack.closeList() }
        if reason == .routeGone { routeGone = true }
        if page == nil { page = back }
    }

    /// The list's page is open or about to open (the hop from "Packlisten"): a reason to
    /// close it counts then, and the list does not come up.
    static func closesList(page: PackPage?, next: PackPage?) -> Bool {
        page == .list || next == .list
    }

    /// The page to show after `closing` went: "Packlisten" after a list that came from
    /// there and was closed by the user; nothing after a list that closed by itself
    /// (route gone, other account), one opened at a route, or any other page.
    static func after(closing: PackPage, fromLists: Bool, reason: PackClosed?) -> PackPage? {
        closing == .list && fromLists && reason == nil ? .lists : nil
    }
}

/// `openPage(.look)` for the packing pages: `OpenPages` closes the page through the
/// presenter, which then knows not to show another page after it, instead of
/// `dismiss`, which it could not tell from "Fertig" or a swipe.
private struct PackLookPage: ViewModifier {
    let close: () -> Void
    /// The page came up.
    let appeared: () -> Void
    @Environment(\.openPages) private var pages
    @State private var id: UUID?

    func body(content: Content) -> some View {
        content
            .onAppear {
                // On `OpenPages` first: `appeared` may end the hop, and a notice that waits
                // must then find this page instead of nothing in its way.
                if id == nil, let pages { id = pages.opened(.look) { close() } }
                appeared()
            }
            // Also while a cover over the whole screen hides it; it comes again with `onAppear`.
            .onDisappear {
                guard let id else { return }
                self.id = nil
                pages?.closed(id)
            }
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
