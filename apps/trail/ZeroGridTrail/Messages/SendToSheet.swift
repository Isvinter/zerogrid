import SwiftUI

/// "Senden an …": sends a tour, a route, a place or a photo from where it stands in the
/// app. What is sent, to whom, and the words with it; then that it was sent.
struct SendToSheet: View {
    @StateObject private var controller: SendToController
    private let close: () -> Void

    /// How long "An Anna gesendet" stays before the sheet closes.
    private static let sentShown: UInt64 = 1_200_000_000

    init(controller: @autoclosure @escaping () -> SendToController, close: @escaping () -> Void) {
        _controller = StateObject(wrappedValue: controller())
        self.close = close
    }

    private var sending: Bool { controller.phase == .sending }

    var body: some View {
        NavigationStack {
            Group {
                if case .sent(let name, let leftOut) = controller.phase {
                    SentPage(what: controller.what, name: name, leftOut: leftOut)
                } else {
                    form
                }
            }
            .background(ZG.Color.ground)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("send-to")
            .navigationTitle(MessageTexts.sendTo)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbar }
        }
        .interactiveDismissDisabled(sending)
        .task { controller.load() }
        // Ends with the sheet, so that it closes no later one.
        .task(id: controller.closesItself) {
            guard controller.closesItself else { return }
            try? await Task.sleep(nanoseconds: Self.sentShown)
            if !Task.isCancelled { close() }
        }
    }

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        if case .sent(_, let leftOut) = controller.phase {
            if leftOut > 0 {
                ToolbarItem(placement: .confirmationAction) {
                    Button(MessageTexts.done, action: close)
                        .accessibilityIdentifier("send-to-done")
                }
            }
        } else {
            ToolbarItem(placement: .cancellationAction) {
                Button(MessageTexts.cancel, action: close)
                    .disabled(sending)
                    .accessibilityIdentifier("send-to-cancel")
            }
        }
    }

    private var form: some View {
        List {
            Section {
                SendWhatRow(what: controller.what)
                if case .failed(let text) = controller.phase {
                    Text(text)
                        .font(.callout)
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("send-to-error")
                }
            }
            if let nobody = controller.nobody {
                Text(nobody)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .listRowBackground(Color.clear)
                    .accessibilityIdentifier("send-to-nobody")
            } else if controller.contacts.isEmpty {
                if !controller.loaded {
                    ProgressView()
                        .frame(maxWidth: .infinity)
                        .listRowBackground(Color.clear)
                }
            } else {
                contacts
                words
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .scrollDismissesKeyboard(.immediately)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !controller.contacts.isEmpty {
                SendBar(
                    text: "", sending: sending, enabled: controller.canSend, identifier: "send-to-go",
                    send: { controller.send() })
            }
        }
    }

    private var contacts: some View {
        Section {
            ForEach(Array(controller.contacts.enumerated()), id: \.element.id) { index, contact in
                ContactChoice(name: MessageTexts.name(contact.name), chosen: contact.id == controller.peer) {
                    controller.peer = contact.id
                }
                .accessibilityIdentifier("send-to-contact-\(index + 1)")
            }
        }
        .disabled(sending)
    }

    private var words: some View {
        Section {
            TextField(MessageTexts.sendToText, text: $controller.text, axis: .vertical)
                .lineLimit(1...4)
                .frame(minHeight: 44)
                .accessibilityIdentifier("send-to-text")
            if case .tour = controller.what.attachment {
                Toggle(MessageTexts.withMedia, isOn: $controller.withMedia)
                    .tint(ZG.Color.accent)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("send-to-media")
            }
        }
        .foregroundStyle(ZG.Color.text)
        .disabled(sending)
    }
}

/// What is sent: its sign, its name and its facts.
private struct SendWhatRow: View {
    let what: SendWhat

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: AttachmentSymbol.name(what.attachment))
                .font(.title3)
                .foregroundStyle(ZG.Color.accent)
                .frame(width: 40, height: 40)
                .background(ZG.Color.selected, in: RoundedRectangle(cornerRadius: 10))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: what.title)
                    .font(.headline)
                    .foregroundStyle(ZG.Color.text)
                if !what.facts.isEmpty {
                    Text(verbatim: what.facts)
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("send-to-what")
    }
}

/// A contact; a tap chooses them.
private struct ContactChoice: View {
    let name: String
    let chosen: Bool
    let choose: () -> Void

    var body: some View {
        Button(action: choose) {
            HStack(spacing: ZG.Space.s3) {
                MessageAvatar(name: name)
                Text(verbatim: name)
                    .foregroundStyle(ZG.Color.text)
                Spacer(minLength: 0)
                if chosen {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(ZG.Color.accent)
                        .accessibilityHidden(true)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

/// "An Anna gesendet", and what could not go along.
private struct SentPage: View {
    let what: SendWhat
    let name: String
    let leftOut: UInt32

    var body: some View {
        ScrollView {
            VStack(spacing: ZG.Space.s3) {
                SendWhatRow(what: what)
                    .padding(ZG.Space.s3)
                    .background(ZG.Color.surface, in: RoundedRectangle(cornerRadius: 10))
                    .padding(.bottom, ZG.Space.s4)
                Image(systemName: "checkmark.circle")
                    .font(.system(size: 56))
                    .foregroundStyle(ZG.Color.accent)
                    .accessibilityHidden(true)
                Text(verbatim: MessageTexts.sentTo(name))
                    .font(.headline)
                    .foregroundStyle(ZG.Color.text)
                    .accessibilityIdentifier("send-to-sent")
                if let note = MessageTexts.leftOut(leftOut) {
                    Text(note)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .accessibilityIdentifier("send-to-left-out")
                }
            }
            .multilineTextAlignment(.center)
            .padding(ZG.Space.s4)
            .frame(maxWidth: .infinity)
        }
    }
}

/// The label of a button that opens "Senden an …".
struct SendToLabel: View {
    var title = MessageTexts.sendTo

    var body: some View {
        // The sign of the way in to the messages.
        Label(title, systemImage: "bubble.left")
    }
}

/// Shows "Senden an …" for what `what` holds, from the view that is in front.
struct SendToPresenter: ViewModifier {
    /// Not observed: it only makes the controller of the sheet.
    let messages: MessagesController
    @Binding var what: SendWhat?

    func body(content: Content) -> some View {
        content.sheet(item: $what) { item in
            SendToSheet(controller: messages.sendTo(item)) {
                // Another one may be open by now.
                if what?.id == item.id { what = nil }
            }
        }
    }
}
