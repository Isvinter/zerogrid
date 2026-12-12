import SwiftUI

/// A message with its number in the conversation, counted from 1 at the top.
struct NumberedMessage: Identifiable {
    let number: Int
    let message: MessageInfo

    var id: String { message.id }
}

/// The messages of one day, numbered on through the whole conversation.
struct NumberedDay: Identifiable {
    let label: String
    let entries: [NumberedMessage]

    /// The first message's id: a day label could come twice if the clocks disagree.
    var id: String { entries.first?.id ?? label }

    /// `MessageTexts.days` with the numbers the bubbles carry for the tests.
    static func of(_ days: [MessageDay]) -> [NumberedDay] {
        var number = 0
        return days.map { day -> NumberedDay in
            let entries = day.messages.map { message -> NumberedMessage in
                number += 1
                return NumberedMessage(number: number, message: message)
            }
            return NumberedDay(label: day.label, entries: entries)
        }
    }
}

/// One conversation: the messages by day, one's own at the right in the accent and
/// the other's at the left on a tile, and below the input. Every state comes from
/// the controller, asked for this page's own `peer`: while the page slides away
/// after the conversation closed, it still shows its name and messages. The input
/// is the conversation's draft, kept in the controller.
struct ChatPage: View {
    @ObservedObject var messages: MessagesController
    let peer: String
    /// The draft as typed; the controller keeps it per conversation.
    @State private var text = ""
    /// The id of the message "Bei mir löschen" asks about.
    @State private var deleting: String?
    @State private var askingClear = false

    var body: some View {
        VStack(spacing: 0) {
            MessagesNotice(messages: messages)
                .padding(.horizontal, ZG.Space.s4)
            ChatThread(
                messages: messages,
                peer: peer,
                retry: { messages.retry($0) },
                remove: { messages.delete($0) },
                askDelete: { deleting = $0 })
            bottom
        }
        .navigationTitle(messages.name(of: peer))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) { menu }
        }
        .onAppear { text = messages.draft(for: peer) }
        .onChange(of: text) { typed in messages.setDraft(typed, for: peer) }
        // A send that failed puts its text back into the draft.
        .onChange(of: messages.restored) { _ in text = messages.draft(for: peer) }
        .confirmationDialog(
            MessageTexts.deleteConfirm,
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            titleVisibility: .visible,
            presenting: deleting
        ) { id in
            Button(MessageTexts.delete, role: .destructive) { messages.delete(id) }
                .accessibilityIdentifier("message-delete-confirm")
            Button(MessageTexts.cancel, role: .cancel) {}
        }
        .confirmationDialog(MessageTexts.clearConfirm, isPresented: $askingClear, titleVisibility: .visible) {
            Button(MessageTexts.clear, role: .destructive) { messages.clear() }
                .accessibilityIdentifier("messages-clear-confirm")
            Button(MessageTexts.cancel, role: .cancel) {}
        }
    }

    /// "⋯" with "Unterhaltung leeren".
    private var menu: some View {
        Menu {
            Button(role: .destructive) {
                askingClear = true
            } label: {
                Label(MessageTexts.clear, systemImage: "trash")
            }
            .accessibilityIdentifier("messages-clear")
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel(MessageTexts.more)
        .accessibilityIdentifier("messages-menu")
    }

    /// The input, or why there is none.
    @ViewBuilder private var bottom: some View {
        if messages.canWrite(to: peer) {
            ChatComposer(text: $text, canSend: messages.canSend(text), send: send)
        } else {
            Text(MessageTexts.gone)
                .font(.callout)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(ZG.Space.s3)
                .overlay(alignment: .top) { ChatLine() }
                .accessibilityIdentifier("messages-gone")
        }
    }

    private func send() {
        messages.setDraft(text, for: peer)
        messages.send()
        // Empty once the send began; a text the controller refused stays.
        text = messages.draft(for: peer)
    }
}

/// A thin line between the messages and what is below them.
private struct ChatLine: View {
    var body: some View {
        Rectangle()
            .fill(ZG.Color.line)
            .frame(height: 1)
    }
}

/// The input of a conversation: one to five lines, the return key breaks the line;
/// "Senden" stays locked while the core would not take the text.
private struct ChatComposer: View {
    @Binding var text: String
    let canSend: Bool
    let send: () -> Void

    var body: some View {
        HStack(alignment: .bottom, spacing: ZG.Space.s2) {
            TextField(MessageTexts.placeholder, text: $text, axis: .vertical)
                .lineLimit(1...5)
                .padding(.horizontal, 14)
                .padding(.vertical, ZG.Space.s2)
                .frame(minHeight: 44)
                .tileBackground(in: RoundedRectangle(cornerRadius: 18))
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(ZG.Color.line, lineWidth: 1))
                .accessibilityIdentifier("messages-input")
            Button(MessageTexts.send, action: send)
                .buttonStyle(ZGButtonStyle(.primary))
                .disabled(!canSend)
                .accessibilityIdentifier("messages-send")
        }
        .padding(.horizontal, ZG.Space.s3)
        .padding(.vertical, ZG.Space.s2)
        .background(ZG.Color.surface)
        .overlay(alignment: .top) { ChatLine() }
    }
}

/// The messages of the open conversation by day. It opens at the end and follows
/// new content as `MessageTexts.follows` says; dragging it lets the keyboard go.
private struct ChatThread: View {
    @ObservedObject var messages: MessagesController
    let peer: String
    let retry: (String) -> Void
    let remove: (String) -> Void
    let askDelete: (String) -> Void
    /// The end of the conversation is on the screen.
    @State private var atEnd = true
    /// The id of the last message as last seen, to tell new content from other changes.
    @State private var lastId: String?

    private static let end = "chat-end"

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 3) {
                    ForEach(days) { day in
                        dayView(day)
                    }
                    Color.clear
                        .frame(height: 1)
                        .id(Self.end)
                        .onAppear { atEnd = true }
                        .onDisappear { atEnd = false }
                }
                .padding(.horizontal, ZG.Space.s3)
                .padding(.bottom, ZG.Space.s2)
            }
            .scrollDismissesKeyboard(.interactively)
            .onAppear {
                lastId = messages.messages(of: peer).last?.id
                proxy.scrollTo(Self.end, anchor: .bottom)
            }
            .onChange(of: messages.messages(of: peer)) { list in
                let last = list.last
                let lastChanged = last?.id != lastId
                lastId = last?.id
                let lastFromMe = last?.fromMe ?? false
                guard MessageTexts.follows(atEnd: atEnd, lastFromMe: lastFromMe, lastChanged: lastChanged) else {
                    return
                }
                // After the new rows are laid out.
                DispatchQueue.main.async {
                    withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo(Self.end, anchor: .bottom) }
                }
            }
        }
    }

    private var days: [NumberedDay] {
        NumberedDay.of(MessageTexts.days(messages.messages(of: peer), now: Date(), calendar: .current))
    }

    @ViewBuilder private func dayView(_ day: NumberedDay) -> some View {
        ChatDayLabel(label: day.label)
        ForEach(day.entries) { entry in
            MessageBubble(
                message: entry.message,
                number: entry.number,
                time: MessageTexts.time(entry.message.sentAtMs, calendar: .current),
                retry: { retry(entry.message.id) },
                remove: { remove(entry.message.id) },
                askDelete: { askDelete(entry.message.id) })
        }
    }
}

/// "Heute", "Gestern" or the date between two thin lines.
private struct ChatDayLabel: View {
    let label: String

    var body: some View {
        HStack(spacing: 10) {
            ChatLine()
            Text(label)
                .font(.caption.weight(.semibold))
                .foregroundStyle(ZG.Color.muted)
                .fixedSize()
            ChatLine()
        }
        .padding(.top, ZG.Space.s2)
        .padding(.bottom, ZG.Space.s1)
    }
}

/// One message: the bubble, and below it the time, that it waits, or that it was not
/// sent with the ways out. The text is shown as it is: no Markdown, no links.
private struct MessageBubble: View {
    let message: MessageInfo
    let number: Int
    let time: String
    let retry: () -> Void
    let remove: () -> Void
    let askDelete: () -> Void

    private var failed: Bool { message.fromMe && message.state == "failed" }
    private var pending: Bool { message.fromMe && message.state == "pending" }

    var body: some View {
        VStack(alignment: message.fromMe ? .trailing : .leading, spacing: ZG.Space.s1) {
            HStack(spacing: 0) {
                if message.fromMe { Spacer(minLength: 56) }
                bubble
                if !message.fromMe { Spacer(minLength: 56) }
            }
            below
        }
        .frame(maxWidth: .infinity, alignment: message.fromMe ? .trailing : .leading)
        .padding(.bottom, ZG.Space.s1)
    }

    private var bubble: some View {
        let shape = RoundedRectangle(cornerRadius: 18)
        return Text(verbatim: message.text)
            .font(.body)
            .foregroundStyle(message.fromMe && !failed ? ZG.Color.onAccent : ZG.Color.text)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .modifier(BubbleBackground(fromMe: message.fromMe, failed: failed))
            .contentShape(shape)
            .contextMenu {
                Button(role: .destructive, action: askDelete) {
                    Label(MessageTexts.delete, systemImage: "trash")
                }
            }
            .accessibilityValue(message.state)
            .accessibilityIdentifier("message-\(number)")
    }

    @ViewBuilder private var below: some View {
        if failed {
            VStack(alignment: .trailing, spacing: 6) {
                HStack(spacing: ZG.Space.s1) {
                    Image(systemName: "exclamationmark.circle")
                        .accessibilityHidden(true)
                    Text(MessageTexts.failed(message.reason))
                }
                .font(.caption.weight(.semibold))
                .foregroundStyle(ZG.Color.danger)
                HStack(spacing: 6) {
                    Button(MessageTexts.retry, action: retry)
                        .buttonStyle(ZGButtonStyle(compact: true))
                        .accessibilityIdentifier("message-retry-\(number)")
                    Button(MessageTexts.remove, action: remove)
                        .buttonStyle(ZGButtonStyle(.danger, compact: true))
                        .accessibilityIdentifier("message-remove-\(number)")
                }
            }
        } else if pending {
            HStack(spacing: ZG.Space.s1) {
                Image(systemName: "clock")
                    .accessibilityHidden(true)
                Text(MessageTexts.pending)
            }
            .font(.caption2)
            .foregroundStyle(ZG.Color.muted)
            .padding(.horizontal, ZG.Space.s1)
        } else {
            Text(time)
                .font(.caption2)
                .monospacedDigit()
                .foregroundStyle(ZG.Color.muted)
                .padding(.horizontal, ZG.Space.s1)
        }
    }
}

/// The fill of a bubble: one's own in the accent, the other's on a tile, one not sent
/// light with a dashed red edge.
private struct BubbleBackground: ViewModifier {
    let fromMe: Bool
    let failed: Bool

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 18)
        if failed {
            content
                .background(ZG.Color.selected, in: shape)
                .overlay(shape.stroke(ZG.Color.danger, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
        } else if fromMe {
            content.background(ZG.Color.accent, in: shape)
        } else {
            content.tileBackground(in: shape)
        }
    }
}
