import SwiftUI

/// A photo of a track being looked at; with `editing`, it can be deleted.
struct ViewedPhoto: Identifiable {
    let item: MediaItem
    let url: URL
    let editing: Bool

    var id: String { item.id }
}

/// One photo, full screen, in full size. Opened only for a photo whose file
/// is on this iPhone; one that cannot be read says so.
struct PhotoViewer: View {
    let photo: ViewedPhoto
    let close: () -> Void
    let delete: () -> Void
    /// Opens "Senden an …", over this cover.
    let sendTo: () -> Void
    @State private var image: UIImage?
    /// The file could not be read (gone from this iPhone meanwhile).
    @State private var unreadable = false
    @State private var asking = false

    var body: some View {
        NavigationStack {
            ZStack {
                Color.black.ignoresSafeArea()
                if let image {
                    Image(uiImage: image)
                        .resizable()
                        .scaledToFit()
                        .accessibilityIdentifier("photo-full")
                        .accessibilityLabel("Foto")
                } else if unreadable {
                    Text(SyncTexts.fileMissing)
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("photo-missing")
                } else {
                    ProgressView()
                }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if image != nil {
                    Button(action: sendTo) {
                        SendToLabel()
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("photo-send-to")
                    .padding(.horizontal, ZG.Space.s4)
                    .padding(.vertical, ZG.Space.s2)
                    .background(Color.black)
                }
            }
            .liveBar()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen", action: close)
                        .accessibilityIdentifier("photo-close")
                }
                if photo.editing {
                    ToolbarItem(placement: .destructiveAction) {
                        Button("Löschen", role: .destructive) { asking = true }
                            .accessibilityIdentifier("photo-delete")
                    }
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
            let url = photo.url
            image = await Task.detached { UIImage(contentsOfFile: url.path) }.value
            unreadable = image == nil
        }
        .alert("Foto löschen?", isPresented: $asking) {
            Button("Löschen", role: .destructive, action: delete)
            Button("Abbrechen", role: .cancel) {}
        }
    }
}

/// A small picture of a photo, made from the file without loading it whole.
struct MediaThumbnail: View {
    let url: URL
    static let size: CGFloat = 64
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            Color.clear
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFill()
            } else {
                Image(systemName: "photo")
                    .foregroundStyle(.secondary)
            }
        }
        .frame(width: Self.size, height: Self.size)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .tileBackground(in: RoundedRectangle(cornerRadius: 8))
        .task(id: url) {
            image = await Task.detached { [url] in PictureFile.image(at: url, maxPixel: 240) }.value
        }
    }
}
