import CoreLocation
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
/// are in front, and close when the account changed. What leads out of them (the
/// account, an own tour or route, a place on the map) is called once they went.
struct MessagesPresenter: ViewModifier {
    @ObservedObject var messages: MessagesController
    @Binding var shown: Bool
    let tools: MessageTools
    /// Opens the account page of the settings.
    let toAccount: () -> Void
    /// Opens the own tour with this id.
    let openTour: (String) -> Void
    /// Opens the own route with this id.
    let openRoute: (String) -> Void
    /// Offers the way to a place.
    let routeHere: (CLLocationCoordinate2D) -> Void
    /// Shows the person with this id on the map.
    let showPerson: (String) -> Void
    /// Where to go once the pages went.
    @State private var wayOut: MessagesExit?

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: $shown, onDismiss: dismissed) {
                MessagesPages(
                    messages: messages,
                    tools: tools,
                    done: { shown = false },
                    leave: { way in
                        wayOut = way
                        shown = false
                    })
                    .openMessagesPage()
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
        // The map page does so itself; the GPS must not go on if it went some other way.
        tools.map.location.release(.place)
        let way = wayOut
        wayOut = nil
        switch way {
        case .account?: toAccount()
        case .tour(let id)?: openTour(id)
        case .route(let id)?: openRoute(id)
        case .place(let at)?: routeHere(CLLocationCoordinate2D(latitude: at.lat, longitude: at.lon))
        case .person(let user)?: showPerson(user)
        case nil: break
        }
    }
}
