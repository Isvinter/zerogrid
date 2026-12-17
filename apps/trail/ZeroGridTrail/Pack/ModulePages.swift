import SwiftUI

/// "Module" as a page over the sheet.
struct ModulesPage: View {
    @ObservedObject var pack: PackController
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ModuleList(pack: pack)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(PackTexts.done) { dismiss() }
                            .accessibilityIdentifier("modules-done")
                    }
                }
        }
    }
}

/// The modules of the account: name, conditions, "n Gegenstände · Gewicht",
/// "ohne: …". A tap opens the form; a new module needs gear first.
struct ModuleList: View {
    @ObservedObject var pack: PackController
    @State private var editing: PackEdit?

    var body: some View {
        List {
            PackMessageLine(pack: pack)
            let noGear = pack.overview?.gear.isEmpty ?? true
            Section {
                Button {
                    editing = .new
                } label: {
                    Label(PackTexts.addModule, systemImage: "plus")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }
                .buttonStyle(ZGButtonStyle())
                .disabled(noGear)
                .accessibilityIdentifier("module-add")
                if pack.overview != nil && noGear {
                    Text(PackTexts.modulesNeedGear)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .accessibilityIdentifier("module-need-gear")
                    NavigationLink {
                        GearList(pack: pack)
                    } label: {
                        Text(PackTexts.listIntroButton)
                    }
                    .accessibilityIdentifier("module-to-gear")
                }
            }
            if let overview = pack.overview {
                if overview.modules.isEmpty {
                    Text(PackTexts.modulesEmpty)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("modules-empty")
                }
                ForEach(Array(overview.modules.enumerated()), id: \.element.id) { index, module in
                    row(module, number: index + 1)
                }
            } else if pack.loading {
                ProgressView()
                    .frame(maxWidth: .infinity)
            }
        }
        .liveBar()
        .navigationTitle(PackTexts.modulesTitle)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await MainActor.run { pack.refresh() } }
        .onAppear { pack.refresh() }
        .sheet(item: $editing) { edit in
            ModuleForm(
                pack: pack, id: edit.entryId,
                module: edit.entryId.flatMap { id in pack.overview?.modules.first { $0.id == id } })
                .openPage(.input)
        }
    }

    private func row(_ module: PackModule, number: Int) -> some View {
        Button {
            editing = .entry(module.id)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text(module.name)
                    .foregroundStyle(ZG.Color.text)
                Text(PackTexts.moduleFacts(module))
                    .font(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
                if let missing = PackTexts.missing(module.weight) {
                    Text(missing)
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .accessibilityIdentifier("module-row-\(number)")
    }
}

/// The form "Modul": name; when it comes along (sports, duration, from which
/// elevation, or only by hand); the gear by category, each ticked with its
/// count. What is typed and ticked stays in the form's own state, filled once
/// when it opens; the gear offered follows the overview, so a piece added or
/// gone elsewhere shows at once without touching the rest. The form closes
/// with a hint if its module is deleted elsewhere.
struct ModuleForm: View {
    @ObservedObject var pack: PackController
    /// The module edited; nil for a new one.
    let id: String?
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var sports: Set<String>
    @State private var duration: String
    @State private var elevation: String
    @State private var manual: Bool
    /// The gear ticked, with the count as typed.
    @State private var picks: [String: String]
    @State private var error: PackFieldError?
    @State private var saving = false
    @State private var askingDelete = false
    /// Saved or deleted here, so the form goes: the module missing from the overview is no news then.
    @State private var leaving = false

    init(pack: PackController, id: String?, module: PackModule?) {
        self.pack = pack
        self.id = id
        _name = State(initialValue: module?.name ?? "")
        _sports = State(initialValue: Set(module?.sports ?? []))
        _duration = State(initialValue: module?.duration ?? "any")
        _elevation = State(initialValue: module?.minEleM.map { String($0) } ?? "")
        _manual = State(initialValue: module?.manualOnly ?? false)
        _picks = State(
            initialValue: Dictionary(
                (module?.items ?? []).map { ($0.gear, String($0.count)) }, uniquingKeysWith: { first, _ in first }))
    }

    /// The name the module has now, for the question before deleting it.
    private var storedName: String {
        pack.overview?.modules.first(where: { $0.id == id })?.name ?? name
    }

    /// No condition at all: the module comes along in every list.
    private var always: Bool {
        !manual && sports.isEmpty && duration == "any"
            && elevation.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        NavigationStack {
            List {
                PackMessageLine(pack: pack)
                Section {
                    TextField(PackTexts.nameLabel, text: $name)
                        .accessibilityIdentifier("module-name")
                    PackFieldErrorLine(error: error, fields: [.name], identifier: "module-error")
                }
                Section(PackTexts.moduleWhen) {
                    conditions
                }
                Section(PackTexts.moduleGear) {
                    gear
                    PackFieldErrorLine(error: error, fields: [.items, .count], identifier: "module-error")
                }
                if id != nil {
                    Section {
                        Button(role: .destructive) {
                            askingDelete = true
                        } label: {
                            Text(PackTexts.delete)
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(ZGButtonStyle(.danger))
                        .accessibilityIdentifier("module-delete")
                    }
                }
            }
            // Scrolling lets the keyboard go: the gear below it comes into reach.
            .scrollDismissesKeyboard(.immediately)
            .confirmationDialog(
                PackTexts.deleteModuleQuestion(storedName), isPresented: $askingDelete, titleVisibility: .visible
            ) {
                Button(PackTexts.delete, role: .destructive) { delete() }
                    .accessibilityIdentifier("module-delete-confirm")
                Button(PackTexts.cancel, role: .cancel) {}
            }
            .liveBar()
            .navigationTitle(PackTexts.moduleForm)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(PackTexts.cancel) { dismiss() }
                        .accessibilityIdentifier("module-cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(PackTexts.save) { save() }
                        .disabled(saving)
                        .accessibilityIdentifier("module-save")
                }
            }
        }
        .onAppear {
            if let ids = pack.overview?.modules.map({ $0.id }) { follow(ids) }
        }
        .onChange(of: pack.overview?.modules.map { $0.id }) { ids in
            if let ids {
                follow(ids)
            } else if !leaving {
                // The overview went: another account. Nothing of the previous one stays open.
                leaving = true
                dismiss()
            }
        }
    }

    // MARK: - Conditions

    /// Sports, duration and elevation; "nur von Hand anhaken" locks the three.
    @ViewBuilder private var conditions: some View {
        ForEach(Array(PackTexts.sports.enumerated()), id: \.offset) { entry in
            let sport = entry.element
            Toggle(
                sport.name,
                isOn: Binding(
                    get: { sports.contains(sport.id) },
                    set: { on in
                        if on { sports.insert(sport.id) } else { sports.remove(sport.id) }
                    })
            )
            .disabled(manual)
            .accessibilityIdentifier("module-sport-\(sport.id)")
        }
        Picker(PackTexts.moduleDuration, selection: $duration) {
            ForEach(Array(PackTexts.durations.enumerated()), id: \.offset) { entry in
                Text(entry.element.name).tag(entry.element.id)
            }
            // A duration of a newer version stays as it is.
            if !PackTexts.durations.contains(where: { $0.id == duration }) {
                Text(duration).tag(duration)
            }
        }
        .pickerStyle(.menu)
        .disabled(manual)
        .accessibilityIdentifier("module-duration")
        HStack(spacing: ZG.Space.s2) {
            Text(PackTexts.moduleElevation)
            Spacer(minLength: ZG.Space.s2)
            Text(PackTexts.elevationFrom)
                .foregroundStyle(ZG.Color.muted)
            TextField(PackTexts.elevationAny, text: $elevation)
                .keyboardType(.numberPad)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .frame(maxWidth: 90)
                .accessibilityLabel(PackTexts.moduleElevation)
                .accessibilityIdentifier("module-ele")
            Text(PackTexts.elevationUnit)
                .foregroundStyle(ZG.Color.muted)
        }
        .disabled(manual)
        PackFieldErrorLine(error: error, fields: [.elevation], identifier: "module-error")
        Toggle(PackTexts.moduleManual, isOn: $manual)
            .accessibilityIdentifier("module-manual")
        if always {
            Text(PackTexts.alwaysHint)
                .font(.footnote)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("module-always")
        }
    }

    // MARK: - Gear

    /// The gear as the overview has it now, by category: a box each, and its count once ticked.
    @ViewBuilder private var gear: some View {
        let groups = packGroups(pack.overview?.gear ?? []) { $0.category }
        ForEach(groups, id: \.category) { group in
            Text(PackTexts.category(group.category))
                .font(.footnote.weight(.semibold))
                .foregroundStyle(ZG.Color.muted)
            ForEach(group.entries, id: \.entry.id) { numbered in
                pick(numbered.entry)
            }
        }
    }

    private func pick(_ piece: PackGear) -> some View {
        let picked = picks[piece.id] != nil
        return HStack(spacing: ZG.Space.s2) {
            Button {
                if picked {
                    picks[piece.id] = nil
                } else {
                    picks[piece.id] = "1"
                }
            } label: {
                HStack(spacing: ZG.Space.s2) {
                    Image(systemName: picked ? "checkmark.square.fill" : "square")
                        .foregroundStyle(picked ? ZG.Color.accent : ZG.Color.muted)
                    Text(piece.name)
                        .foregroundStyle(ZG.Color.text)
                    Spacer(minLength: ZG.Space.s2)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(piece.name)
            .accessibilityAddTraits(picked ? .isSelected : [])
            .accessibilityIdentifier("module-pick-\(piece.id)")
            if picked {
                TextField(
                    "1",
                    text: Binding(get: { picks[piece.id] ?? "" }, set: { picks[piece.id] = $0 })
                )
                .keyboardType(.numberPad)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .frame(width: 56)
                .accessibilityLabel(PackTexts.moduleCount(piece.name))
                .accessibilityIdentifier("module-count-\(piece.id)")
            }
        }
    }

    // MARK: - Saving

    /// The module as it is now: a form whose module went elsewhere closes with the hint.
    private func follow(_ ids: [String]) {
        guard !leaving, let id, !ids.contains(id) else { return }
        leaving = true
        pack.showMessage(PackTexts.moduleDeletedElsewhere)
        dismiss()
    }

    private func fieldError(_ code: String) -> PackFieldError? {
        PackTexts.fieldError(code: code).map { PackFieldError(field: $0.field, text: $0.text) }
    }

    private func save() {
        guard !saving else { return }
        // The gear still there, in the order of the overview, with the counts typed.
        var items: [PackModuleItem] = []
        for piece in pack.overview?.gear ?? [] {
            guard let typed = picks[piece.id] else { continue }
            guard case .value(let count?) = PackInput.whole(typed) else {
                error = fieldError("pack_count")
                return
            }
            items.append(PackModuleItem(gear: piece.id, count: count))
        }
        let input: PackModuleInput
        if manual {
            input = PackModuleInput(
                name: name, sports: [], duration: "any", minEleM: nil, manualOnly: true, items: items)
        } else {
            guard case .value(let metres) = PackInput.whole(elevation) else {
                error = fieldError("pack_elevation")
                return
            }
            input = PackModuleInput(
                name: name, sports: PackTexts.sports.map { $0.id }.filter { sports.contains($0) },
                duration: duration, minEleM: metres, manualOnly: false, items: items)
        }
        error = nil
        let id = id
        saving = true
        Task { @MainActor in
            let result = await pack.save(module: input, id: id)
            saving = false
            switch result {
            case .done:
                leaving = true
                dismiss()
            case .field(let field, let text):
                error = PackFieldError(field: field, text: text)
            case .gone:
                // The hint is in the message line of the page below.
                leaving = true
                dismiss()
            case .failed:
                // The text is in the message line on top.
                break
            }
        }
    }

    private func delete() {
        guard let id else { return }
        leaving = true
        Task { @MainActor in
            if await pack.deleteModule(id) {
                dismiss()
            } else {
                leaving = false
            }
        }
    }
}
