import SwiftUI

/// The packing list of the route opened in `PackController`: sport, duration
/// and modules on top, the weight and how far it is packed, then the gear by
/// category to tick off. Every state comes from the core's last answer; a tap
/// asks for a step and never waits, so ticking fast is never blocked.
struct PackListPage: View {
    @ObservedObject var pack: PackController
    @Environment(\.dismiss) private var dismiss
    /// "Zur Ausrüstung" shows the gear inside this page.
    @State private var showingGear = false
    @State private var adding = false
    @State private var showingRemoved = false
    /// "Haken zurücksetzen" was tapped with this many ticks.
    @State private var resetting: UInt32?
    @State private var askingDelete = false

    var body: some View {
        NavigationStack {
            List {
                PackMessageLine(pack: pack)
                content
            }
            .liveBar()
            .navigationTitle(pack.openRoute?.name ?? "")
            .navigationBarTitleDisplayMode(.inline)
            // Pulling reads the list again, also after a read that failed and left only the message.
            .refreshable {
                await MainActor.run {
                    if let route = pack.openRoute { pack.open(route: route.id, name: route.name) }
                }
            }
            .toolbar {
                // A read runs: shown in the bar, so that the list below does not move.
                ToolbarItem(placement: .cancellationAction) {
                    if pack.loading {
                        ProgressView()
                            .accessibilityIdentifier("pack-loading")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(PackTexts.done) { dismiss() }
                        .accessibilityIdentifier("pack-done")
                }
            }
            .navigationDestination(isPresented: $showingGear) {
                GearList(pack: pack)
            }
            .sheet(isPresented: $adding) {
                PackAddPage(pack: pack)
                    .openPage(.input)
            }
            .confirmationDialog(
                PackTexts.resetQuestion(resetting ?? 0),
                isPresented: Binding(get: { resetting != nil }, set: { if !$0 { resetting = nil } }),
                titleVisibility: .visible
            ) {
                Button(PackTexts.reset, role: .destructive) { pack.resetChecks() }
                    .accessibilityIdentifier("pack-reset-confirm")
                Button(PackTexts.cancel, role: .cancel) {}
            }
            .confirmationDialog(
                PackTexts.deleteListQuestion(route: pack.openRoute?.name ?? ""),
                isPresented: $askingDelete, titleVisibility: .visible
            ) {
                Button(PackTexts.deleteList, role: .destructive) { pack.deleteList() }
                    .accessibilityIdentifier("pack-delete-confirm")
                Button(PackTexts.cancel, role: .cancel) {}
            }
        }
    }

    // MARK: - States

    @ViewBuilder private var content: some View {
        if pack.unreadable {
            // Newer or damaged: it can only be removed, so the route gets a fresh one.
            Text(PackTexts.unreadable)
                .font(.callout)
                .foregroundStyle(ZG.Color.text)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("pack-unreadable")
            deleteButton
        } else if let list = pack.list {
            if list.hasModules {
                choices(list)
                summary(list)
                items(list)
                extras(list)
            } else {
                // Without modules nothing comes into a list: what to do first, and the way there.
                Section {
                    Text(PackTexts.listIntro)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("pack-list-intro")
                    Button {
                        showingGear = true
                    } label: {
                        Text(PackTexts.listIntroButton)
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ZGButtonStyle(.primary))
                    .accessibilityIdentifier("pack-to-gear")
                }
            }
            if list.exists {
                deleteButton
            }
        } else if pack.loading {
            ProgressView()
                .frame(maxWidth: .infinity)
        }
    }

    private var deleteButton: some View {
        Section {
            Button(role: .destructive) {
                askingDelete = true
            } label: {
                Text(PackTexts.deleteList)
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle(.danger))
            .accessibilityIdentifier("pack-delete")
        }
    }

    // MARK: - Sport, duration, modules

    @ViewBuilder private func choices(_ list: PackListInfo) -> some View {
        Section(PackTexts.sportsTitle) {
            LazyVGrid(
                columns: Array(repeating: GridItem(.flexible(), spacing: ZG.Space.s2), count: 3),
                spacing: ZG.Space.s2
            ) {
                ForEach(list.sports, id: \.sport) { state in
                    sportChip(state)
                }
            }
            .padding(.vertical, ZG.Space.s1)
        }
        Section(PackTexts.lengthTitle) {
            Picker(
                PackTexts.lengthTitle,
                selection: Binding(get: { list.length }, set: { pack.setLength($0) })
            ) {
                ForEach(Array(PackTexts.lengths.enumerated()), id: \.offset) { entry in
                    Text(entry.element.name).tag(entry.element.id)
                }
                // A length of a newer version stays as it is.
                if !PackTexts.lengths.contains(where: { $0.id == list.length }) {
                    Text(list.length).tag(list.length)
                }
            }
            .pickerStyle(.menu)
            .accessibilityIdentifier("pack-length")
        }
        if !list.modules.isEmpty {
            Section(PackTexts.modulesTitle) {
                ForEach(list.modules, id: \.id) { module in
                    Button {
                        pack.setModule(module.id, on: !module.on)
                    } label: {
                        HStack(spacing: ZG.Space.s2) {
                            Image(systemName: module.on ? "checkmark.square.fill" : "square")
                                .foregroundStyle(module.on ? ZG.Color.accent : ZG.Color.muted)
                            Text(module.name)
                                .foregroundStyle(ZG.Color.text)
                            Spacer(minLength: 0)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(module.name)
                    .accessibilityAddTraits(module.on ? .isSelected : [])
                    .accessibilityIdentifier("pack-module-\(module.id)")
                }
            }
        }
    }

    /// A sport to tick; the sports of the route carry a mark.
    private func sportChip(_ state: PackSportState) -> some View {
        let shape = RoundedRectangle(cornerRadius: 8)
        return Button {
            pack.setSport(state.sport, on: !state.on)
        } label: {
            HStack(spacing: 4) {
                if state.fromRoute {
                    Image(systemName: "map")
                        .font(.system(size: 11))
                        .accessibilityHidden(true)
                }
                Text(PackTexts.sport(state.sport))
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            .font(.system(size: 13, weight: state.on ? .semibold : .regular))
            .foregroundStyle(state.on ? ZG.Color.onAccent : ZG.Color.text)
            .frame(maxWidth: .infinity, minHeight: 36)
            .tileBackground(in: shape, fill: state.on ? ZG.Color.accent : nil)
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityValue(state.fromRoute ? PackTexts.fromRoute : "")
        .accessibilityAddTraits(state.on ? .isSelected : [])
        .accessibilityIdentifier("pack-sport-\(state.sport)")
    }

    // MARK: - Weight and progress

    @ViewBuilder private func summary(_ list: PackListInfo) -> some View {
        Section {
            if list.total == 0 {
                Text(PackTexts.listEmpty)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("pack-empty")
            } else {
                Text(PackTexts.summary(list.weight))
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.text)
                    .accessibilityIdentifier("pack-weight")
                if let missing = PackTexts.missing(list.weight) {
                    Text(missing)
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("pack-missing")
                }
                HStack(spacing: ZG.Space.s2) {
                    Text(PackTexts.progress(packed: list.packed, total: list.total))
                        .font(.callout)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.text)
                        .accessibilityIdentifier("pack-progress")
                    Spacer(minLength: ZG.Space.s2)
                    Button(PackTexts.reset) { resetting = list.packed }
                        .buttonStyle(ZGButtonStyle(compact: true))
                        .disabled(list.packed == 0)
                        .accessibilityIdentifier("pack-reset")
                }
            }
        }
    }

    // MARK: - Items

    @ViewBuilder private func items(_ list: PackListInfo) -> some View {
        ForEach(list.groups, id: \.category) { group in
            Section(PackTexts.category(group.category)) {
                ForEach(group.items, id: \.id) { item in
                    itemRow(item)
                }
            }
        }
    }

    /// A tap on the row ticks it; swiping strikes it from this list (no
    /// question: it can be brought back below).
    private func itemRow(_ item: PackItem) -> some View {
        Button {
            pack.setChecked(item.id, checked: !item.checked)
        } label: {
            HStack(spacing: ZG.Space.s2) {
                Image(systemName: item.checked ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(item.checked ? ZG.Color.accent : ZG.Color.muted)
                VStack(alignment: .leading, spacing: 2) {
                    Text(PackTexts.title(item))
                        .foregroundStyle(item.checked ? ZG.Color.muted : ZG.Color.text)
                    let sources = PackTexts.sources(item)
                    if !sources.isEmpty {
                        Text(sources)
                            .font(.footnote)
                            .foregroundStyle(ZG.Color.muted)
                    }
                }
                Spacer(minLength: ZG.Space.s2)
                Text(PackTexts.itemWeight(item))
                    .font(.callout)
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(item.checked ? PackTexts.packed : "")
        .accessibilityAddTraits(item.checked ? .isSelected : [])
        .accessibilityIdentifier("pack-item-\(item.id)")
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            Button(PackTexts.strike) { pack.removeItem(item.id) }
                .tint(ZG.Color.danger)
                .accessibilityIdentifier("pack-strike-\(item.id)")
        }
        .contextMenu {
            Button(PackTexts.strike) { pack.removeItem(item.id) }
        }
    }

    // MARK: - Adding and struck gear

    @ViewBuilder private func extras(_ list: PackListInfo) -> some View {
        Section {
            Button {
                adding = true
            } label: {
                Label(PackTexts.addGear, systemImage: "plus")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("pack-add")
            if !list.removed.isEmpty {
                Button {
                    showingRemoved.toggle()
                } label: {
                    HStack(spacing: ZG.Space.s2) {
                        Text(PackTexts.showRemoved(list.removed.count))
                            .foregroundStyle(ZG.Color.text)
                        Spacer(minLength: ZG.Space.s2)
                        Image(systemName: showingRemoved ? "chevron.up" : "chevron.down")
                            .font(.footnote.weight(.semibold))
                            .foregroundStyle(ZG.Color.muted)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityValue(showingRemoved ? "aufgeklappt" : "")
                .accessibilityIdentifier("pack-removed-toggle")
                if showingRemoved {
                    ForEach(list.removed, id: \.id) { removed in
                        HStack(spacing: ZG.Space.s2) {
                            Text(removed.name)
                                .foregroundStyle(ZG.Color.muted)
                            Spacer(minLength: ZG.Space.s2)
                            Button(PackTexts.restore) { pack.restoreItem(removed.id) }
                                .buttonStyle(ZGButtonStyle(compact: true))
                                .accessibilityIdentifier("pack-restore-\(removed.id)")
                        }
                    }
                }
            }
        }
    }
}

/// "Gegenstand hinzufügen": the gear of the account that the list does not
/// show yet, by category, and "Neuen Gegenstand anlegen". A tap adds the piece
/// with the count above; the page stays open for more, as in Base.
struct PackAddPage: View {
    @ObservedObject var pack: PackController
    @Environment(\.dismiss) private var dismiss
    @State private var count = "1"
    @State private var error: PackFieldError?
    /// "Neuen Gegenstand anlegen" was tapped with this count.
    @State private var newCount: UInt32?

    var body: some View {
        NavigationStack {
            List {
                PackMessageLine(pack: pack)
                Section(PackTexts.addCount) {
                    TextField(PackTexts.addCount, text: $count)
                        .keyboardType(.numberPad)
                        .monospacedDigit()
                        .accessibilityIdentifier("pack-add-count")
                    PackFieldErrorLine(error: error, fields: [.count], identifier: "pack-add-error")
                }
                offer
                Section {
                    Button {
                        if let value = readCount() { newCount = value }
                    } label: {
                        Label(PackTexts.addNew, systemImage: "plus")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("pack-add-new")
                }
            }
            .liveBar()
            .navigationTitle(PackTexts.addGear)
            .navigationBarTitleDisplayMode(.inline)
            // Scrolling lets the keyboard of the count go: the gear below it comes into reach.
            .scrollDismissesKeyboard(.immediately)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(PackTexts.addClose) { dismiss() }
                        .accessibilityIdentifier("pack-add-close")
                }
            }
            .sheet(isPresented: Binding(get: { newCount != nil }, set: { if !$0 { newCount = nil } })) {
                let chosen = newCount ?? 1
                GearForm(pack: pack, id: nil, gear: nil) { id in
                    // The piece stays in the gear also if adding it fails; it is offered here then.
                    add(id, count: chosen)
                }
                .openPage(.input)
            }
        }
        .onAppear { pack.refresh() }
    }

    /// The gear not in the list yet; nothing before the overview was read.
    @ViewBuilder private var offer: some View {
        if let overview = pack.overview {
            let listed = Set((pack.list?.groups ?? []).flatMap { group in group.items.map { $0.id } })
            let offered = overview.gear.filter { !listed.contains($0.id) }
            if offered.isEmpty {
                Text(PackTexts.addNone)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("pack-add-none")
            }
            ForEach(packGroups(offered) { $0.category }, id: \.category) { group in
                Section(PackTexts.category(group.category)) {
                    ForEach(group.entries, id: \.entry.id) { numbered in
                        let piece = numbered.entry
                        Button {
                            if let value = readCount() { add(piece.id, count: value) }
                        } label: {
                            HStack(spacing: ZG.Space.s2) {
                                Text(piece.name)
                                    .foregroundStyle(ZG.Color.text)
                                Spacer(minLength: ZG.Space.s2)
                                Text(PackTexts.gearWeight(piece))
                                    .font(.callout)
                                    .monospacedDigit()
                                    .foregroundStyle(ZG.Color.muted)
                            }
                            .contentShape(Rectangle())
                        }
                        .accessibilityIdentifier("pack-add-\(piece.id)")
                    }
                }
            }
        } else if pack.loading {
            ProgressView()
                .frame(maxWidth: .infinity)
        }
    }

    /// The count typed, or nil after showing the error at its field.
    private func readCount() -> UInt32? {
        guard case .value(let value?) = PackInput.whole(count) else {
            error = PackTexts.fieldError(code: "pack_count").map { PackFieldError(field: $0.field, text: $0.text) }
            return nil
        }
        error = nil
        return value
    }

    /// Adds through the controller; a count the core refuses shows at the count field.
    private func add(_ gear: String, count: UInt32) {
        Task { @MainActor in
            if case .field(let field, let text) = await pack.addItem(gear: gear, count: count) {
                error = PackFieldError(field: field, text: text)
            }
        }
    }
}
