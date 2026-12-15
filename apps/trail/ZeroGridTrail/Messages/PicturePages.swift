import SwiftUI
import UIKit

/// The picture of a message over the whole screen, on black; two fingers enlarge it.
struct MessageImagePage: View {
    /// What it is, for VoiceOver: "Bild von Anna".
    let title: String
    /// Where its file is; nil if it is gone.
    let file: () async -> URL?
    let close: () -> Void
    @State private var image: UIImage?
    @State private var unreadable = false

    /// Enough to enlarge it, without keeping a panorama in memory as a whole.
    private static let maxPixel = 3200

    var body: some View {
        NavigationStack {
            ZStack {
                Color.black.ignoresSafeArea()
                if let image {
                    ZoomableImage(image: image)
                        .ignoresSafeArea(edges: .bottom)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(Text(verbatim: title))
                        .accessibilityAddTraits(.isImage)
                        .accessibilityIdentifier("message-image-full")
                } else if unreadable {
                    Text(MessageTexts.fileState("failed", image: true) ?? "")
                        .foregroundStyle(.secondary)
                } else {
                    ProgressView()
                }
            }
            .liveBar()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(MessageTexts.close, action: close)
                        .accessibilityIdentifier("message-image-close")
                }
            }
            .toolbarBackground(.visible, for: .navigationBar)
            .toolbarBackground(Color.black, for: .navigationBar)
            .toolbarColorScheme(.dark, for: .navigationBar)
        }
        // Dark only here: a preferred scheme would also reach the page below and stay there
        // after closing, in the light look.
        .environment(\.colorScheme, .dark)
        .task {
            let url = await file()
            let maxPixel = Self.maxPixel
            let read = await Task.detached { url.flatMap { PictureFile.image(at: $0, maxPixel: maxPixel) } }.value
            image = read
            unreadable = read == nil
        }
    }
}

/// A picture that fits the view and can be enlarged and moved.
private struct ZoomableImage: UIViewRepresentable {
    let image: UIImage

    func makeUIView(context: Context) -> ZoomView { ZoomView(image: image) }

    func updateUIView(_ view: ZoomView, context: Context) {}
}

private final class ZoomView: UIScrollView, UIScrollViewDelegate {
    private let picture: UIImageView
    private var fitted = CGSize.zero

    init(image: UIImage) {
        picture = UIImageView(image: image)
        super.init(frame: .zero)
        picture.contentMode = .scaleAspectFit
        addSubview(picture)
        delegate = self
        maximumZoomScale = 5
        showsHorizontalScrollIndicator = false
        showsVerticalScrollIndicator = false
        contentInsetAdjustmentBehavior = .never
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    /// Also called while scrolling; only another size (the iPhone turned) fits the picture anew.
    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.size != fitted else { return }
        fitted = bounds.size
        zoomScale = 1
        picture.frame = CGRect(origin: .zero, size: fitted)
        contentSize = fitted
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { picture }
}

/// The pictures of the camera or the photo library before they are sent: each can be
/// taken out. It closes once all were sent; what could not be stays. The files are
/// copies of its own and go with it.
struct PictureConfirm: View {
    @ObservedObject var messages: MessagesController
    /// To whom.
    let name: String
    /// The draft, which goes with the first picture.
    let text: String
    /// Sends these and answers with those that were not sent.
    let send: (_ list: [MessageAttachment], _ done: @escaping ([MessageAttachment]) -> Void) -> Void
    let close: () -> Void
    @State private var batch: PictureBatch

    init(
        messages: MessagesController, name: String, text: String, batch: PictureBatch,
        send: @escaping (_ list: [MessageAttachment], _ done: @escaping ([MessageAttachment]) -> Void) -> Void,
        close: @escaping () -> Void
    ) {
        self.messages = messages
        self.name = name
        self.text = text
        self.send = send
        self.close = close
        _batch = State(initialValue: batch)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: ZG.Space.s3) {
                    MessagesNotice(messages: messages)
                    pictures
                }
                .padding(ZG.Space.s4)
            }
            .background(ZG.Color.ground)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                SendBar(
                    notice: batch.notice, text: text, sending: messages.attaching, enabled: true,
                    identifier: "picture-send", send: sendAll)
            }
            .liveBar()
            .navigationTitle(Text(verbatim: name))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(MessageTexts.cancel, action: close)
                        .disabled(messages.attaching)
                        .accessibilityIdentifier("picture-cancel")
                }
            }
        }
        .interactiveDismissDisabled(messages.attaching)
        .onDisappear { LibraryImport.discard(batch.pictures) }
    }

    @ViewBuilder private var pictures: some View {
        if batch.pictures.count == 1 {
            cell(0, batch.pictures[0], large: true)
        } else {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 3), spacing: 6) {
                ForEach(Array(batch.pictures.enumerated()), id: \.element) { index, picture in
                    cell(index, picture, large: false)
                }
            }
        }
    }

    private func cell(_ index: Int, _ picture: URL, large: Bool) -> some View {
        ChosenPicture(url: picture, number: index + 1, large: large, locked: messages.attaching) {
            remove(picture)
        }
    }

    private func remove(_ picture: URL) {
        batch.remove(picture)
        LibraryImport.discard([picture])
        if batch.pictures.isEmpty { close() }
    }

    private func sendAll() {
        send(batch.attachments) { notSent in
            LibraryImport.discard(batch.keep(notSent))
            if batch.pictures.isEmpty { close() }
        }
    }
}

/// A picture about to be sent, with "✕" at its corner.
private struct ChosenPicture: View {
    let url: URL
    let number: Int
    /// The only one: as a whole, instead of a square of it.
    let large: Bool
    let locked: Bool
    let remove: () -> Void
    @State private var image: UIImage?
    @State private var unreadable = false

    var body: some View {
        picture
            // What hangs over its cell is cut off, but would still cover the "✕" beside it.
            .allowsHitTesting(false)
            .clipShape(RoundedRectangle(cornerRadius: 10))
            .overlay {
                if unreadable {
                    RoundedRectangle(cornerRadius: 10).stroke(ZG.Color.line, lineWidth: 1)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(MessageTexts.picture(number))
            .accessibilityAddTraits(.isImage)
            .overlay(alignment: .topTrailing) { removeButton }
            .task(id: url) {
                let url = url
                let maxPixel = large ? 1600 : 480
                let read = await Task.detached { PictureFile.image(at: url, maxPixel: maxPixel) }.value
                guard !Task.isCancelled else { return }
                image = read
                unreadable = read == nil
            }
    }

    @ViewBuilder private var picture: some View {
        if large, let image {
            Image(uiImage: image)
                .resizable()
                .scaledToFit()
                .frame(maxHeight: 440)
        } else {
            ZG.Color.tile
                .aspectRatio(1, contentMode: .fit)
                .overlay { content }
                .clipped()
        }
    }

    @ViewBuilder private var content: some View {
        if let image {
            Image(uiImage: image)
                .resizable()
                .scaledToFill()
        } else if unreadable {
            Image(systemName: "photo")
                .font(.title2)
                .foregroundStyle(ZG.Color.muted)
        } else {
            ProgressView()
        }
    }

    private var removeButton: some View {
        Button(action: remove) {
            Image(systemName: "xmark")
                .font(.system(size: 12, weight: .bold))
                .foregroundStyle(ZG.Color.text)
                .frame(width: 28, height: 28)
                .panelBackground(in: Circle())
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(locked)
        .opacity(locked ? 0.4 : 1)
        .accessibilityLabel(MessageTexts.removePicture(number))
        .accessibilityIdentifier("picture-remove-\(number)")
    }
}

/// The lower edge of the pages that send something: what goes along, and "Senden".
struct SendBar: View {
    var notice: String?
    let text: String
    let sending: Bool
    let enabled: Bool
    let identifier: String
    let send: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            if let notice {
                Text(notice)
                    .font(.subheadline)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            TextGoesAlong(text: text)
            SendButton(sending: sending, enabled: enabled, identifier: identifier, send: send)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, ZG.Space.s4)
        .padding(.vertical, 10)
        .background(ZG.Color.surface)
        .overlay(alignment: .top) { ChatLine() }
    }
}

/// "Dein Text geht mit: „…“"; nothing without a text.
struct TextGoesAlong: View {
    let text: String

    var body: some View {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty {
            Text(verbatim: MessageTexts.textGoesAlong(text))
                .font(.subheadline)
                .foregroundStyle(ZG.Color.muted)
                .lineLimit(2)
        }
    }
}

/// "Senden" over the whole width; "Wird gesendet …" while it runs.
struct SendButton: View {
    let sending: Bool
    let enabled: Bool
    let identifier: String
    let send: () -> Void

    var body: some View {
        Button(action: send) {
            HStack(spacing: ZG.Space.s2) {
                if sending { ProgressView().tint(ZG.Color.onAccent) }
                Text(sending ? MessageTexts.sending : MessageTexts.send)
            }
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(ZGButtonStyle(.primary))
        .disabled(sending || !enabled)
        .accessibilityIdentifier(identifier)
    }
}
