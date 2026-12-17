import SwiftUI

/// The category a new piece of gear starts with: the one chosen last, for
/// this run of the app (as Base keeps it for its session). Read and written
/// on the main thread only.
@MainActor
enum GearMemory {
    static var lastCategory = PackTexts.categories.first?.id ?? "other"
}

/// "Ausrüstung" as a page over the sheet.
struct GearPage: View {
    @ObservedObject var pack: PackController
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            GearList(pack: pack)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(PackTexts.done) { dismiss() }
                            .accessibilityIdentifier("gear-done")
                    }
                }
        }
    }
}

/// The gear of the account by category: name, weight or "–", "am Körper",
/// "in n Modulen". A tap opens the form; also shown inside the page of a list
/// ("Zur Ausrüstung").
struct GearList: View {
    @ObservedObject var pack: PackController
    @State private var editing: PackEdit?

    var body: some View {
        List {
            PackMessageLine(pack: pack)
            Section {
                Button {
                    editing = .new
                } label: {
                    Label(PackTexts.addGear, systemImage: "plus")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("gear-add")
            }
            if let overview = pack.overview {
                if overview.gear.isEmpty {
                    Text(PackTexts.gearEmpty)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("gear-empty")
                }
                ForEach(packGroups(overview.gear) { $0.category }, id: \.category) { group in
                    Section(PackTexts.category(group.category)) {
                        ForEach(group.entries, id: \.entry.id) { numbered in
                            row(numbered.entry, number: numbered.number)
                        }
                    }
                }
            } else if pack.loading {
                ProgressView()
                    .frame(maxWidth: .infinity)
            }
        }
        .liveBar()
        .navigationTitle(PackTexts.gearTitle)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await MainActor.run { pack.refresh() } }
        .onAppear { pack.refresh() }
        .sheet(item: $editing) { edit in
            GearForm(
                pack: pack, id: edit.entryId,
                gear: edit.entryId.flatMap { id in pack.overview?.gear.first { $0.id == id } })
                .openPage(.input)
        }
    }

    private func row(_ gear: PackGear, number: Int) -> some View {
        Button {
            editing = .entry(gear.id)
        } label: {
            HStack(spacing: ZG.Space.s2) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(gear.name)
                        .foregroundStyle(ZG.Color.text)
                    let facts = PackTexts.gearFacts(gear)
                    if !facts.isEmpty {
                        Text(facts)
                            .font(.footnote)
                            .foregroundStyle(ZG.Color.muted)
                    }
                }
                Spacer(minLength: ZG.Space.s2)
                Text(PackTexts.gearWeight(gear))
                    .font(.callout)
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
            }
            .contentShape(Rectangle())
        }
        .accessibilityIdentifier("gear-row-\(number)")
    }
}

/// The form "Gegenstand": name, category, weight in grams, "trage ich am
/// Körper". What is typed stays in the form's own state, filled once when it
/// opens: a sync round that changes the gear does not touch it. The form
/// closes with a hint if its piece is deleted elsewhere.
struct GearForm: View {
    @ObservedObject var pack: PackController
    /// The piece edited; nil for a new one.
    let id: String?
    /// After a new piece was stored, with its id; the form then closes.
    let created: ((String) -> Void)?
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var category: String
    @State private var weight: String
    @State private var worn: Bool
    @State private var error: PackFieldError?
    @State private var saving = false
    @State private var askingDelete = false
    /// Saved or deleted here, so the form goes: the piece missing from the overview is no news then.
    @State private var leaving = false
    /// A new piece took the category chosen last (on the main thread, at the first appearance).
    @State private var rememberedCategory = false

    init(pack: PackController, id: String?, gear: PackGear?, created: ((String) -> Void)? = nil) {
        self.pack = pack
        self.id = id
        self.created = created
        _name = State(initialValue: gear?.name ?? "")
        // A new piece: the category chosen last is set when the form appears (`GearMemory` is
        // of the main actor, which a view's `init` is not on every SDK).
        _category = State(initialValue: gear?.category ?? PackTexts.categories.first?.id ?? "other")
        _weight = State(initialValue: gear?.weightG.map { String($0) } ?? "")
        _worn = State(initialValue: gear?.worn ?? false)
    }

    var body: some View {
        NavigationStack {
            List {
                PackMessageLine(pack: pack)
                Section {
                    TextField(PackTexts.nameLabel, text: $name)
                        .accessibilityIdentifier("gear-name")
                    PackFieldErrorLine(error: error, fields: [.name], identifier: "gear-error")
                    Picker(PackTexts.categoryLabel, selection: $category) {
                        ForEach(Array(PackTexts.categories.enumerated()), id: \.offset) { entry in
                            Text(entry.element.name).tag(entry.element.id)
                        }
                        // A category of a newer version stays as it is.
                        if !PackTexts.categories.contains(where: { $0.id == category }) {
                            Text(category).tag(category)
                        }
                    }
                    .pickerStyle(.menu)
                    .accessibilityIdentifier("gear-category")
                    HStack(spacing: ZG.Space.s2) {
                        Text(PackTexts.weightLabel)
                        TextField(PackTexts.noWeight, text: $weight)
                            .keyboardType(.numberPad)
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                            .accessibilityLabel(PackTexts.weightLabel)
                            .accessibilityIdentifier("gear-weight")
                        Text(PackTexts.grams)
                            .foregroundStyle(ZG.Color.muted)
                    }
                    PackFieldErrorLine(error: error, fields: [.weight], identifier: "gear-error")
                    Toggle(PackTexts.wornLabel, isOn: $worn)
                        .accessibilityIdentifier("gear-worn")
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
                        .accessibilityIdentifier("gear-delete")
                    }
                }
            }
            // Scrolling lets the keyboard go: the rows below it come into reach.
            .scrollDismissesKeyboard(.immediately)
            .confirmationDialog(question, isPresented: $askingDelete, titleVisibility: .visible) {
                Button(PackTexts.delete, role: .destructive) { delete() }
                    .accessibilityIdentifier("gear-delete-confirm")
                Button(PackTexts.cancel, role: .cancel) {}
            }
            .liveBar()
            .navigationTitle(PackTexts.gearForm)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(PackTexts.cancel) { dismiss() }
                        .accessibilityIdentifier("gear-cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(PackTexts.save) { save() }
                        .disabled(saving)
                        .accessibilityIdentifier("gear-save")
                }
            }
        }
        .onAppear {
            if id == nil && !rememberedCategory {
                rememberedCategory = true
                category = GearMemory.lastCategory
            }
            if let ids = pack.overview?.gear.map({ $0.id }) { follow(ids) }
        }
        .onChange(of: pack.overview?.gear.map { $0.id }) { ids in
            if let ids {
                follow(ids)
            } else if !leaving {
                // The overview went: another account. Nothing of the previous one stays open.
                leaving = true
                dismiss()
            }
        }
    }

    /// "‚Helm‘ löschen? Er steht in 2 Modulen …", with the modules as the overview has them now.
    private var question: String {
        if let id, let gear = pack.overview?.gear.first(where: { $0.id == id }) {
            return PackTexts.deleteGearQuestion(gear)
        }
        return PackTexts.deleteGearQuestion(
            PackGear(id: id ?? "", name: name, category: category, weightG: nil, worn: worn, modules: 0))
    }

    /// The gear as it is now: a form whose piece went elsewhere closes with the hint.
    private func follow(_ ids: [String]) {
        guard !leaving, let id, !ids.contains(id) else { return }
        leaving = true
        pack.showMessage(PackTexts.gearDeletedElsewhere)
        dismiss()
    }

    private func save() {
        guard !saving else { return }
        let grams: UInt32?
        switch PackInput.grams(weight) {
        case .value(let value): grams = value
        case .invalid:
            error = PackTexts.fieldError(code: "pack_weight").map { PackFieldError(field: $0.field, text: $0.text) }
            return
        }
        error = nil
        let input = PackGearInput(name: name, category: category, weightG: grams, worn: worn)
        let id = id
        let category = category
        saving = true
        Task { @MainActor in
            let result = await pack.save(gear: input, id: id)
            saving = false
            switch result {
            case .done(let stored):
                if id == nil {
                    GearMemory.lastCategory = category
                    created?(stored)
                }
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
            if await pack.deleteGear(id) {
                dismiss()
            } else {
                leaving = false
            }
        }
    }
}
