import SwiftUI

/// The texts of deleting photos, for the chosen ones and for one in the full view.
enum PhotoTexts {
    static let library = "Bilder in deiner Mediathek werden nicht gelöscht."

    /// The question before deleting `count` photos; with an account they go on every
    /// device. Whether the library holds a copy, Trail does not know and does not say.
    static func question(count: Int, account: Bool) -> (title: String, message: String) {
        let title = count == 1 ? "Foto löschen?" : "\(count) Fotos löschen?"
        guard account else { return (title, library) }
        let everywhere =
            count == 1
            ? "Mit Konto wird es auf allen Geräten gelöscht." : "Mit Konto werden sie auf allen Geräten gelöscht."
        return (title, "\(everywhere) \(library)")
    }

    /// Some of the chosen photos stayed.
    static func failed(_ count: Int) -> String {
        count == 1 ? "1 Foto konnte nicht gelöscht werden." : "\(count) Fotos konnten nicht gelöscht werden."
    }
}

/// At the bottom of the sheet while photos of the open tour are chosen:
/// "Fertig" and "3 löschen", which asks first.
struct PhotoChoiceBar: View {
    @ObservedObject var tracks: TracksController

    var body: some View {
        let count = tracks.chosenPhotos.count
        HStack(spacing: ZG.Space.s3) {
            Button {
                tracks.endChoosing()
            } label: {
                Text("Fertig")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("photos-done")
            Button(role: .destructive) {
                tracks.askDeleteChosen()
            } label: {
                Text("\(count) löschen")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(ZGButtonStyle(.danger))
            .disabled(count == 0)
            .accessibilityIdentifier("photos-delete")
        }
        .padding(ZG.Space.s2)
        .panelBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.group))
    }
}

/// The tick in the corner of a chosen photo.
struct ChosenMark: View {
    var body: some View {
        Image(systemName: "checkmark.circle.fill")
            .font(.title3)
            .symbolRenderingMode(.palette)
            .foregroundStyle(ZG.Color.onAccent, ZG.Color.accent)
            .padding(ZG.Space.s1)
            .accessibilityHidden(true)
    }
}
