import SwiftUI

/// "Tour …" and "Route …": the own ones, newest first, with a search; one is chosen and sent.
struct ChoicePage: View {
    @ObservedObject var messages: MessagesController
    let kind: ChoiceKind
    let all: [MessageChoice]
    /// To whom.
    let name: String
    /// The draft, which goes along.
    let text: String
    /// Sends what was chosen and answers with what was not sent.
    let send: (_ list: [MessageAttachment], _ done: @escaping ([MessageAttachment]) -> Void) -> Void
    let close: () -> Void
    @State private var search = ""
    @State private var chosen: String?
    @State private var withMedia = true

    var body: some View {
        let found = MessageChoice.found(all, search)
        NavigationStack {
            VStack(spacing: 0) {
                MessagesNotice(messages: messages)
                    .padding(.horizontal, ZG.Space.s4)
                    .padding(.vertical, ZG.Space.s1)
                if !all.isEmpty { searchField }
                if found.isEmpty {
                    emptyText
                } else {
                    list(found)
                }
                if kind == .tour && !all.isEmpty { mediaSwitch }
            }
            .background(ZG.Color.ground)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if !all.isEmpty {
                    SendBar(
                        text: text, sending: messages.attaching, enabled: selected(in: found) != nil,
                        identifier: "choice-send", send: { sendChosen(in: found) })
                }
            }
            .liveBar()
            .navigationTitle(Text(verbatim: kind.title(to: name)))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(MessageTexts.cancel, action: close)
                        .disabled(messages.attaching)
                        .accessibilityIdentifier("choice-cancel")
                }
            }
        }
        .interactiveDismissDisabled(messages.attaching)
    }

    private var searchField: some View {
        HStack(spacing: ZG.Space.s2) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(ZG.Color.muted)
                .accessibilityHidden(true)
            TextField(kind.search, text: $search)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .frame(minHeight: 44)
                .accessibilityIdentifier("choice-search")
        }
        .padding(.horizontal, ZG.Space.s3)
        .background(ZG.Color.surface, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(ZG.Color.line, lineWidth: 1))
        .padding(.horizontal, ZG.Space.s4)
        .padding(.vertical, ZG.Space.s2)
    }

    private var emptyText: some View {
        Text(kind.emptyText(all: all.count))
            .font(.callout)
            .foregroundStyle(ZG.Color.muted)
            .fixedSize(horizontal: false, vertical: true)
            .padding(ZG.Space.s4)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .accessibilityIdentifier("choice-empty")
    }

    private func list(_ found: [MessageChoice]) -> some View {
        List {
            ForEach(Array(found.enumerated()), id: \.element.id) { index, choice in
                ChoiceRow(choice: choice, chosen: choice.id == chosen) { chosen = choice.id }
                    .accessibilityIdentifier("choice-\(index + 1)")
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .scrollDismissesKeyboard(.immediately)
    }

    /// Below the list, not in it: with many tours it would stand far down.
    private var mediaSwitch: some View {
        Toggle(MessageTexts.withMedia, isOn: $withMedia)
            .tint(ZG.Color.accent)
            .foregroundStyle(ZG.Color.text)
            .padding(.horizontal, ZG.Space.s4)
            .frame(minHeight: 44)
            .background(ZG.Color.surface, in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).stroke(ZG.Color.line, lineWidth: 1))
            .padding(.horizontal, ZG.Space.s4)
            .padding(.vertical, ZG.Space.s2)
            .accessibilityIdentifier("choice-media")
    }

    /// One that the search hides is not sent.
    private func selected(in found: [MessageChoice]) -> String? {
        found.first { $0.id == chosen }?.id
    }

    private func sendChosen(in found: [MessageChoice]) {
        guard let id = selected(in: found) else { return }
        send([kind.attachment(id, withMedia: withMedia)]) { notSent in
            if notSent.isEmpty { close() }
        }
    }
}

/// One tour or route; the chosen one has a tick.
private struct ChoiceRow: View {
    let choice: MessageChoice
    let chosen: Bool
    let choose: () -> Void

    var body: some View {
        Button(action: choose) {
            HStack(spacing: ZG.Space.s3) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: choice.title)
                        .foregroundStyle(ZG.Color.text)
                    Text(verbatim: choice.facts)
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                }
                Spacer(minLength: 0)
                if chosen {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(ZG.Color.accent)
                        .accessibilityHidden(true)
                }
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}
