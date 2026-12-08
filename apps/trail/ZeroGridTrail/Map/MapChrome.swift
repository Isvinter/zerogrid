import SwiftUI

/// During a recording, directly above the sheet: "Foto", "Sprachnotiz" and
/// "Text", one tap each and big enough for gloves.
struct MediaRow: View {
    @ObservedObject var media: MediaController

    var body: some View {
        HStack(spacing: ZG.Space.s2) {
            Button {
                media.openCamera()
            } label: {
                MediaButtonLabel(title: "Foto", symbol: "camera")
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("media-photo")
            VoiceButton(media: media)
            Button {
                media.openNote()
            } label: {
                MediaButtonLabel(title: "Text", symbol: "square.and.pencil")
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("media-text")
        }
    }
}

/// At the right above the sheet: the camera (without a recording) and the own position.
struct MapSideColumn: View {
    @ObservedObject var controller: MapController
    @ObservedObject var media: MediaController
    let chrome: MapChrome

    var body: some View {
        VStack(alignment: .trailing, spacing: ZG.Space.s3) {
            if chrome.camera {
                // The photo goes to the library; during a recording "Foto" in the row takes its place.
                Button {
                    media.openCamera()
                } label: {
                    Image(systemName: "camera")
                        .font(.title2)
                        .foregroundStyle(Color.primary)
                        .frame(width: 48, height: 48)
                        .panelBackground(in: Circle())
                }
                .accessibilityIdentifier("camera")
                .accessibilityLabel("Kamera")
            }
            if chrome.locationButton {
                LocationButton(accuracy: controller.locationAccuracy, on: controller.locating) {
                    controller.toggleLocation()
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }
}
