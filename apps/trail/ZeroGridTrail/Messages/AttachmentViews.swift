import SwiftUI
import UIKit

/// What the bubbles of a conversation ask its page for.
struct AttachmentActions {
    /// The file of the picture of a message; nil unless it is here.
    let file: (String) async -> URL?
    let fetchImage: (String) -> Void
    let openImage: (MessageInfo) -> Void
    /// A button of a card.
    let perform: (AttachmentCard.Action, MessageInfo) -> Void
}

/// What a message carries, in its bubble: a picture, or the card of a point, a route, a
/// tour or something newer.
struct AttachmentContent: View {
    static let cardWidth: CGFloat = 296

    let message: MessageInfo
    let number: Int
    /// The other's name.
    let name: String
    /// It was asked for and waits for its file.
    let wished: Bool
    let waitsForWifi: Bool
    let actions: AttachmentActions
    let askDelete: () -> Void

    var body: some View {
        if case .image(let width, let height, let file)? = message.attachment {
            MessagePicture(
                message: message, number: number, name: name, width: width, height: height, file: file,
                actions: actions)
                .accessibilityAction(named: MessageTexts.delete, askDelete)
        } else if let card = AttachmentCard(message, wished: wished, waitsForWifi: waitsForWifi) {
            AttachmentCardView(
                card: card, symbol: AttachmentSymbol.name(message.attachment), number: number,
                perform: { actions.perform($0, message) }, askDelete: askDelete)
        }
    }
}

/// The SF Symbols of attachments, of messages and of what is about to be sent.
enum AttachmentSymbol {
    private static let image = "photo"
    private static let point = "mappin.and.ellipse"
    private static let route = "arrow.triangle.turn.up.right.diamond"
    private static let tour = "figure.walk"

    static func name(_ attachment: AttachmentInfo?) -> String {
        switch attachment {
        case .image: return image
        case .point: return point
        case .route: return route
        case .tour: return tour
        case .live, .call, .unknown, nil: return "doc"
        }
    }

    static func name(_ attachment: MessageAttachment) -> String {
        switch attachment {
        case .picture: return image
        case .point: return point
        case .route: return route
        case .tour: return tour
        }
    }
}

// MARK: - A card

/// The sign, the name and the facts, what became of it, and below that the buttons. The
/// card has its own ground, so that it reads the same in both bubbles.
private struct AttachmentCardView: View {
    let card: AttachmentCard
    let symbol: String
    let number: Int
    let perform: (AttachmentCard.Action) -> Void
    let askDelete: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            head
            ForEach(Array(card.states.enumerated()), id: \.offset) { entry in
                AttachmentStateLine(state: entry.element)
            }
            ForEach(Array(card.rows.enumerated()), id: \.offset) { entry in
                row(entry.element)
            }
        }
        .padding(10)
        .frame(maxWidth: AttachmentContent.cardWidth, alignment: .leading)
        .background(ZG.Color.surface, in: RoundedRectangle(cornerRadius: 16))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("message-attachment-\(number)")
    }

    private var head: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol)
                .font(.title3)
                .foregroundStyle(ZG.Color.accent)
                .frame(width: 40, height: 40)
                .background(ZG.Color.selected, in: RoundedRectangle(cornerRadius: 10))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: card.title)
                    .font(.headline)
                    .foregroundStyle(ZG.Color.text)
                    .fixedSize(horizontal: false, vertical: true)
                if !card.facts.isEmpty {
                    Text(verbatim: card.facts)
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .accessibilityAction(named: MessageTexts.delete, askDelete)
        }
    }

    private func row(_ buttons: [AttachmentCard.Button]) -> some View {
        HStack(spacing: ZG.Space.s2) {
            ForEach(buttons, id: \.title) { button in
                Button(button.title) { perform(button.action) }
                    .buttonStyle(ZGButtonStyle())
                    .disabled(!button.enabled)
                    .accessibilityIdentifier(button.action.identifier(number))
            }
        }
    }
}

/// A line about the file or what was taken over.
private struct AttachmentStateLine: View {
    let state: AttachmentCard.State

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            if let mark = state.mark {
                AttachmentMarkView(mark: mark)
            }
            Text(state.text)
                .fixedSize(horizontal: false, vertical: true)
        }
        .font(emphasised ? .footnote.weight(.semibold) : .footnote)
        .foregroundStyle(color)
    }

    private var emphasised: Bool { state.mark == .check || state.mark == .alert }

    private var color: Color {
        switch state.mark {
        case .check: return ZG.Color.accent
        case .alert: return ZG.Color.danger
        default: return ZG.Color.muted
        }
    }
}

private struct AttachmentMarkView: View {
    let mark: AttachmentMark

    var body: some View {
        Group {
            switch mark {
            case .clock: Image(systemName: "clock")
            case .alert: Image(systemName: "exclamationmark.circle")
            case .check: Image(systemName: "checkmark")
            case .spinner: ProgressView().controlSize(.small)
            }
        }
        .accessibilityHidden(true)
    }
}

// MARK: - A picture

/// The small pictures of the conversations. Reading one blocks: off the main thread.
enum MessagePictures {
    private static let cache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        // Bytes; about twenty-five pictures.
        cache.totalCostLimit = 50_000_000
        return cache
    }()

    static func small(at url: URL) -> UIImage? {
        guard let name = PictureKey.of(url) else { return nil }
        let key = name as NSString
        if let kept = cache.object(forKey: key) { return kept }
        guard let image = PictureFile.image(at: url, maxPixel: 800) else { return nil }
        cache.setObject(image, forKey: key, cost: Int(image.size.width * image.size.height) * 4)
        return image
    }
}

/// The picture of a message in a box that has its size before the picture is there; or
/// why there is none, with "Laden" where that can help.
private struct MessagePicture: View {
    let message: MessageInfo
    let number: Int
    let name: String
    let width: UInt32
    let height: UInt32
    let file: String
    let actions: AttachmentActions
    @State private var image: UIImage?
    /// The file is here, but no picture could be read from it.
    @State private var unreadable = false

    var body: some View {
        let box = PictureBox(
            width: width, height: height, file: file, fromMe: message.fromMe, unreadable: unreadable)
        content(box)
            .frame(width: box.size.width, height: box.size.height)
            .background(ZG.Color.surface)
            .clipShape(RoundedRectangle(cornerRadius: 16))
            // It came, or came anew.
            .onChange(of: file) { _ in unreadable = false }
    }

    @ViewBuilder private func content(_ box: PictureBox) -> some View {
        if box.shows {
            picture(box)
        } else if box.signOnly {
            sign(box)
        } else {
            words(box)
        }
    }

    private func picture(_ box: PictureBox) -> some View {
        Button {
            actions.openImage(message)
        } label: {
            ZStack {
                Color.clear
                if let image {
                    Image(uiImage: image)
                        .resizable()
                        .scaledToFill()
                        // What hangs over the box, which is only cut off, takes no taps.
                        .allowsHitTesting(false)
                } else {
                    ProgressView()
                }
            }
            .frame(width: box.size.width, height: box.size.height)
            .clipped()
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityIdentifier("message-image-\(number)")
        .task { await read() }
    }

    /// Too small for words: only the sign, and all of the box is the button.
    @ViewBuilder private func sign(_ box: PictureBox) -> some View {
        if box.offers {
            Button(action: fetch) {
                symbol(box)
                    .frame(width: box.size.width, height: box.size.height)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(box.words ?? ""), \(MessageTexts.fetch)")
            .accessibilityIdentifier("message-fetch-\(number)")
        } else {
            symbol(box)
                .frame(width: box.size.width, height: box.size.height)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(box.words ?? "")
        }
    }

    private func words(_ box: PictureBox) -> some View {
        VStack(spacing: 6) {
            symbol(box)
            Text(box.words ?? "")
                .font(.subheadline)
                .foregroundStyle(ZG.Color.muted)
                .multilineTextAlignment(.center)
            if box.offers {
                Button(MessageTexts.fetch, action: fetch)
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("message-fetch-\(number)")
            }
        }
        .padding(6)
    }

    @ViewBuilder private func symbol(_ box: PictureBox) -> some View {
        if let mark = box.mark {
            AttachmentMarkView(mark: mark)
                .font(.title3)
                .foregroundStyle(ZG.Color.muted)
        } else {
            Image(systemName: "photo")
                .font(.title3)
                .foregroundStyle(ZG.Color.muted)
                .accessibilityHidden(true)
        }
    }

    private var label: String {
        MessageTexts.previewTitle(
            .image(width: width, height: height, file: file), name: name, fromMe: message.fromMe)
    }

    private func fetch() {
        actions.fetchImage(message.id)
    }

    private func read() async {
        let url = await actions.file(message.id)
        let read = await Task.detached { url.flatMap { MessagePictures.small(at: $0) } }.value
        guard !Task.isCancelled else { return }
        image = read
        unreadable = read == nil
    }
}
