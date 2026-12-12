import SwiftUI

/// The count of unread messages as a small capsule in the accent.
struct MessageBadge: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.caption.weight(.bold))
            .monospacedDigit()
            .foregroundStyle(ZG.Color.onAccent)
            .lineLimit(1)
            .padding(.horizontal, 6)
            .frame(minWidth: 20, minHeight: 20)
            .background(ZG.Color.accent, in: Capsule())
    }
}

/// The way to the messages over the map: a round button like the camera, the count
/// of unread messages at its upper right.
struct MessagesEntryButton: View {
    @ObservedObject var messages: MessagesController
    let open: () -> Void

    var body: some View {
        let badge = MessageTexts.badge(messages.unread)
        Button(action: open) {
            Image(systemName: "bubble.left")
                .font(.title2)
                .foregroundStyle(Color.primary)
                .frame(width: 48, height: 48)
                .panelBackground(in: Circle())
        }
        .accessibilityIdentifier("messages-open")
        .accessibilityLabel(MessageTexts.title)
        .accessibilityValue(badge)
        // Beside the button, not in it: the tests read the count on its own.
        .overlay(alignment: .topTrailing) {
            if !badge.isEmpty {
                MessageBadge(text: badge)
                    .overlay(Capsule().stroke(ZG.Color.surface, lineWidth: 2))
                    .offset(x: 5, y: -4)
                    .allowsHitTesting(false)
                    .accessibilityIdentifier("messages-badge")
            }
        }
    }
}

/// The notice of a new message, in the look of `Notice`: "Kim: Bin am Parkplatz".
/// A tap opens the conversation.
struct MessageHintView: View {
    let hint: MessageHint
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            Text(verbatim: hint.text)
                .font(.callout)
                .foregroundStyle(Color.primary)
                .lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(12)
                .frame(maxWidth: 480)
                .panelBackground(in: RoundedRectangle(cornerRadius: 12))
                .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("messages-hint")
    }
}

/// The hint of the controller, while there is one; `open` gets the peer of a tapped one.
struct MessageHintRow: View {
    @ObservedObject var messages: MessagesController
    let open: (String) -> Void

    var body: some View {
        if let hint = messages.hint {
            MessageHintView(hint: hint) {
                if let peer = messages.tappedHint() { open(peer) }
            }
        }
    }
}

/// Presents the message pages over the sheet. They tell the controller that they
/// are in front, and close when the account changed. "Zum Konto" leads to the
/// account page once the pages went.
struct MessagesPresenter: ViewModifier {
    @ObservedObject var messages: MessagesController
    @Binding var shown: Bool
    /// Opens the account page of the settings.
    let toAccount: () -> Void
    /// "Zum Konto" was tapped: the account page follows once the pages went.
    @State private var wantsAccount = false

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: $shown, onDismiss: dismissed) {
                MessagesPages(
                    messages: messages,
                    done: { shown = false },
                    toAccount: {
                        wantsAccount = true
                        shown = false
                    })
            }
            .onChange(of: messages.closed) { closed in
                guard closed else { return }
                shown = false
                messages.acknowledgeClosed()
            }
    }

    /// The pages went: the next time they open at the list.
    private func dismissed() {
        if messages.openPeer != nil { messages.closeChat() }
        if wantsAccount {
            wantsAccount = false
            toAccount()
        }
    }
}
