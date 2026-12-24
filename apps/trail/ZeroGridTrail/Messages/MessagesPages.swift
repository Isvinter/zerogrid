import SwiftUI

/// A page pushed over the list of conversations.
enum MessagesRoute: Hashable {
    /// "Neue Nachricht": whom to write to.
    case pick
    /// The conversation with this peer.
    case chat(String)
}

/// The message pages: the conversations, and over them the choice of a contact or
/// one conversation. Which conversation is open is the controller's `openPeer`, so
/// that a tapped row, a tapped hint, a chosen contact and a conversation the
/// controller closed (emptied, other account) all go the same way.
struct MessagesPages: View {
    @ObservedObject var messages: MessagesController
    @Environment(\.wake) private var wake
    let tools: MessageTools
    let done: () -> Void
    /// Closes the pages, then leads there.
    let leave: (MessagesExit) -> Void
    /// "Neue Nachricht" shows the choice of a contact.
    @State private var picking = false

    var body: some View {
        NavigationStack(path: path) {
            MessagesList(
                messages: messages, live: tools.live, done: done, toAccount: { leave(.account) },
                pick: { picking = true })
                .navigationDestination(for: MessagesRoute.self) { route in
                    destination(route)
                }
        }
        .onAppear {
            messages.setPagesShown(true)
            messages.refresh()
            // The first time, iOS asks whether messages may be announced.
            wake?.messagesOpened()
        }
        .onDisappear { messages.setPagesShown(false) }
    }

    @ViewBuilder private func destination(_ route: MessagesRoute) -> some View {
        switch route {
        case .pick:
            MessagesPick(messages: messages) { peer in
                picking = false
                messages.open(peer: peer)
            }
        case .chat(let peer):
            ChatPage(messages: messages, peer: peer, tools: tools, sync: tools.sync, calls: tools.calls, leave: leave)
                // A tapped notice swaps one conversation for another in place: without its own
                // identity the page kept its state, and the draft of one went to the other.
                .id(peer)
        }
    }

    /// The pages over the list, as the controller and the choice stand; signed out only the list.
    private var path: Binding<[MessagesRoute]> {
        Binding(
            get: {
                guard messages.signedIn else { return [] }
                if let peer = messages.openPeer { return [.chat(peer)] }
                return picking ? [.pick] : []
            },
            set: { routes in
                switch routes.last {
                case .chat(let peer)?:
                    picking = false
                    if messages.openPeer != peer { messages.open(peer: peer) }
                case .pick?:
                    picking = true
                    if messages.openPeer != nil { messages.closeChat() }
                case nil:
                    picking = false
                    if messages.openPeer != nil { messages.closeChat() }
                }
            })
    }
}

/// "Nachrichten": one row per conversation, newest first as the core orders them.
struct MessagesList: View {
    @ObservedObject var messages: MessagesController
    @ObservedObject var live: LiveController
    let done: () -> Void
    let toAccount: () -> Void
    let pick: () -> Void
    /// "Live-Standort senden" stands over the list.
    @State private var startingLive = false

    var body: some View {
        List {
            MessagesNotice(messages: messages)
            if messages.signedIn {
                LiveEntryRow(live: live) { startingLive = true }
            }
            content
        }
        .listStyle(.plain)
        .refreshable { await MainActor.run { messages.refresh() } }
        .liveBar()
        .sheet(isPresented: $startingLive) {
            LiveStartSheet(live: live, messages: messages, peer: nil, close: { startingLive = false })
                .openPage(.input)
        }
        .navigationTitle(MessageTexts.title)
        .navigationBarTitleDisplayMode(.large)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                if messages.signedIn {
                    Button(action: pick) {
                        HStack(spacing: ZG.Space.s1) {
                            Image(systemName: "square.and.pencil")
                            Text(MessageTexts.newMessage)
                        }
                    }
                    .accessibilityIdentifier("messages-new")
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                Button(MessageTexts.done, action: done)
                    .accessibilityIdentifier("messages-done")
            }
        }
    }

    @ViewBuilder private var content: some View {
        if !messages.signedIn {
            signedOut
        } else if messages.chats.isEmpty {
            Text(MessageTexts.empty)
                .font(.callout)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
                .listRowSeparator(.hidden)
                .accessibilityIdentifier("messages-empty")
        } else {
            ForEach(Array(messages.chats.enumerated()), id: \.element.peer) { index, chat in
                ChatRow(chat: chat, number: index + 1, sends: live.people.contains { $0.user == chat.peer }) {
                    messages.open(peer: chat.peer)
                }
            }
        }
    }

    @ViewBuilder private var signedOut: some View {
        Text(MessageTexts.signedOut)
            .font(.callout)
            .foregroundStyle(ZG.Color.text)
            .fixedSize(horizontal: false, vertical: true)
            .listRowSeparator(.hidden)
        Button(action: toAccount) {
            Text(MessageTexts.toAccount)
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(ZGButtonStyle(.primary))
        .listRowSeparator(.hidden)
        .accessibilityIdentifier("messages-to-account")
    }
}

/// One conversation in the list: the initial, the name, the last text, its time and
/// the count of unread messages. Not a button: the count must stay its own element
/// for the tests, which a button would merge into its label.
private struct ChatRow: View {
    let chat: ChatInfo
    let number: Int
    /// The other one sends the live position.
    let sends: Bool
    let open: () -> Void

    var body: some View {
        let name = MessageTexts.name(chat.name)
        let unread = chat.unread > 0
        HStack(spacing: ZG.Space.s3) {
            MessageAvatar(name: name)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: ZG.Space.s2) {
                    Text(verbatim: name)
                        .font(.body.weight(unread ? .bold : .semibold))
                        .foregroundStyle(ZG.Color.text)
                        .lineLimit(1)
                    if sends {
                        Image(systemName: LiveSymbol.name)
                            .font(.system(size: 17))
                            .foregroundStyle(ZG.Color.accent)
                            .accessibilityLabel(LiveTexts.sends)
                            .accessibilityIdentifier("live-mark-\(number)")
                    }
                    Spacer(minLength: ZG.Space.s2)
                    Text(MessageTexts.listTime(chat.lastAtMs, now: Date(), calendar: .current))
                        .font(.subheadline.weight(unread ? .semibold : .regular))
                        .monospacedDigit()
                        .foregroundStyle(unread ? ZG.Color.accent : ZG.Color.muted)
                }
                HStack(spacing: ZG.Space.s2) {
                    Text(verbatim: MessageTexts.preview(chat))
                        .font(.subheadline)
                        .foregroundStyle(unread ? ZG.Color.text : ZG.Color.muted)
                        .lineLimit(1)
                    Spacer(minLength: ZG.Space.s2)
                    if unread {
                        MessageBadge(text: MessageTexts.badge(chat.unread))
                            .accessibilityIdentifier("messages-chat-badge-\(number)")
                    }
                }
            }
        }
        .padding(.vertical, ZG.Space.s1)
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isButton)
        .accessibilityIdentifier("messages-chat-\(number)")
    }
}

/// The initial of a name in a round tile.
struct MessageAvatar: View {
    let name: String

    var body: some View {
        Text(verbatim: String(name.prefix(1)).uppercased())
            .font(.headline)
            .foregroundStyle(ZG.Color.accent)
            .frame(width: 44, height: 44)
            .background(ZG.Color.selected, in: Circle())
            .accessibilityHidden(true)
    }
}

/// "Neue Nachricht": the listed contacts one has no conversation with yet; the
/// choice opens the empty conversation.
struct MessagesPick: View {
    @ObservedObject var messages: MessagesController
    let choose: (String) -> Void

    var body: some View {
        let contacts = MessageTexts.pickable(contacts: messages.contacts, chats: messages.chats)
        List {
            MessagesNotice(messages: messages)
            Section {
                if contacts.isEmpty {
                    Text(emptyText)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("messages-pick-empty")
                }
                ForEach(Array(contacts.enumerated()), id: \.element.id) { index, contact in
                    contactRow(contact, number: index + 1)
                }
            } header: {
                // As written, not in capitals: the tests find it by its words.
                Text(MessageTexts.pickTitle)
                    .textCase(nil)
            }
        }
        .listStyle(.insetGrouped)
        .liveBar()
        .navigationTitle(MessageTexts.newMessage)
        .navigationBarTitleDisplayMode(.inline)
    }

    private func contactRow(_ contact: MessageContact, number: Int) -> some View {
        let name = MessageTexts.name(contact.name)
        return Button {
            choose(contact.id)
        } label: {
            HStack(spacing: ZG.Space.s3) {
                MessageAvatar(name: name)
                Text(verbatim: name)
                    .foregroundStyle(ZG.Color.text)
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityIdentifier("messages-contact-\(number)")
    }

    /// No other account at the server, or a conversation with each already.
    private var emptyText: String {
        messages.contacts.contains { $0.listed } ? MessageTexts.allTalking : MessageTexts.noContacts
    }
}

/// The error of the message pages as a line on top of the page in front; a tap lets it go.
struct MessagesNotice: View {
    @ObservedObject var messages: MessagesController

    var body: some View {
        if let message = messages.message {
            Button {
                messages.clearMessage()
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
            .accessibilityIdentifier("messages-notice")
        }
    }
}
