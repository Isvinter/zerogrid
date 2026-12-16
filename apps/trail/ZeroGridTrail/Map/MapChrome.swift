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

/// At the right above the sheet: "Wegpunkte setzen", the messages, the camera (without a
/// recording) and the own position. The switch and the messages stand on top, clear of the row
/// of the media during a recording.
struct MapSideColumn: View {
    @ObservedObject var controller: MapController
    @ObservedObject var media: MediaController
    /// Not observed: the switch observes it.
    let plan: PlanController
    /// Not observed: the button observes it for its count.
    let messages: MessagesController
    let chrome: MapChrome
    let openMessages: () -> Void

    var body: some View {
        VStack(alignment: .trailing, spacing: ZG.Space.s3) {
            if chrome.waypointToggle {
                WaypointToggle(plan: plan)
            }
            if chrome.messages {
                MessagesEntryButton(messages: messages, open: openMessages)
            }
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
