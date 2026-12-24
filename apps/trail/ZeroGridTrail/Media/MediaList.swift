import AVFoundation
import Combine
import SwiftUI

/// Plays the voice notes, one at a time.
@MainActor
final class VoicePlayer: NSObject, ObservableObject, AVAudioPlayerDelegate {
    /// The note that plays.
    @Published private(set) var playing: String?
    private let audioUse: AudioUse
    private var player: AVAudioPlayer?
    private var calls: AnyCancellable?

    init(_ audioUse: AudioUse? = nil) {
        self.audioUse = audioUse ?? .shared
        super.init()
        calls = self.audioUse.callBegins.sink { [weak self] in self?.stop() }
    }

    /// Plays the note, or stops it if it plays.
    func toggle(_ id: String, url: URL) {
        let again = playing == id
        stop()
        guard !again else { return }
        do {
            try audioUse.take(.playback)
            let player = try AVAudioPlayer(contentsOf: url)
            player.delegate = self
            player.play()
            self.player = player
            playing = id
        } catch {
            playing = nil
        }
    }

    func stop() {
        player?.stop()
        player = nil
        if playing != nil {
            playing = nil
            audioUse.release()
        }
    }

    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in self.stop() }
    }
}

/// The photos and notes of one section of a track, or of the whole tour
/// (`section == nil`). With `editing` ("Wegpunkte setzen" off, this section
/// chosen): add a note, put in pictures, change and delete. A photo whose
/// file is not on this iPhone shows what became of it instead. While photos
/// of the open tour are chosen, a tap on a photo chooses it.
struct MediaList: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var media: MediaController
    @ObservedObject var sync: SyncController
    @ObservedObject var player: VoicePlayer
    let trackId: String
    let items: [MediaItem]
    let section: Int?
    let editing: Bool

    private var key: String { section.map(String.init) ?? "tour" }
    private var photos: [MediaItem] { items.filter { $0.kind == "photo" } }
    private var notes: [MediaItem] { items.filter { $0.kind != "photo" } }
    /// "Auswählen" runs for the tour these photos belong to.
    private var choosing: Bool { tracks.choosingPhotos && tracks.selected?.summary.id == trackId }

    var body: some View {
        if !items.isEmpty || editing {
            VStack(alignment: .leading, spacing: 8) {
                if !photos.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(Array(photos.enumerated()), id: \.element.id) { index, item in
                                let chosen = choosing && tracks.chosenPhotos.contains(item.id)
                                if item.fileState != "here" {
                                    PendingFile(sync: sync, item: item)
                                        .disabled(choosing)
                                        .frame(minWidth: MediaThumbnail.size, minHeight: MediaThumbnail.size)
                                        .frame(maxWidth: 140)
                                        .padding(.horizontal, 4)
                                        .tileBackground(in: RoundedRectangle(cornerRadius: 8))
                                        .overlay(alignment: .topTrailing) { if chosen { ChosenMark() } }
                                        // While choosing, the whole tile takes the tap; "Jetzt laden" waits.
                                        .overlay {
                                            if choosing {
                                                Color.clear
                                                    .contentShape(Rectangle())
                                                    .onTapGesture { tracks.toggle(photo: item.id) }
                                            }
                                        }
                                        .accessibilityElement(children: .contain)
                                        .accessibilityIdentifier("photo-\(key)-\(index)")
                                        .accessibilityValue(chosen ? "gewählt" : "")
                                } else if let url = tracks.fileURL(item) {
                                    Button {
                                        if choosing {
                                            tracks.toggle(photo: item.id)
                                        } else {
                                            media.viewing = ViewedPhoto(item: item, url: url)
                                        }
                                    } label: {
                                        MediaThumbnail(url: url)
                                            .overlay(alignment: .topTrailing) { if chosen { ChosenMark() } }
                                    }
                                    .buttonStyle(.plain)
                                    .accessibilityIdentifier("photo-\(key)-\(index)")
                                    .accessibilityLabel("Foto \(time(item))")
                                    .accessibilityValue(chosen ? "gewählt" : "")
                                }
                            }
                        }
                    }
                }
                ForEach(Array(notes.enumerated()), id: \.element.id) { index, item in
                    NoteRow(
                        tracks: tracks, media: media, sync: sync, player: player, item: item,
                        identifier: "note-\(key)-\(index)", editing: editing)
                }
                if editing {
                    HStack(spacing: 8) {
                        Button {
                            media.note = .section(track: trackId, section: section)
                        } label: {
                            Label("Notiz", systemImage: "square.and.pencil")
                                .frame(maxWidth: .infinity, minHeight: 44)
                        }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("add-note-\(key)")
                        Button {
                            media.picking = PickTarget(track: trackId, section: section)
                        } label: {
                            Label("Bild einfügen", systemImage: "photo.badge.plus")
                                .frame(maxWidth: .infinity, minHeight: 44)
                        }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("insert-image-\(key)")
                    }
                    .font(.callout)
                }
            }
            .padding(.leading, 6)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("media-\(key)")
        }
    }

    private func time(_ item: MediaItem) -> String {
        item.timeMs.map(TracksController.time) ?? ""
    }
}

/// A note or a voice note: its text, playing, and with "Wegpunkte setzen" off
/// changing, turning into text and deleting.
private struct NoteRow: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var media: MediaController
    @ObservedObject var sync: SyncController
    @ObservedObject var player: VoicePlayer
    let item: MediaItem
    let identifier: String
    let editing: Bool

    private var voice: Bool { item.kind == "voice" }
    /// A voice note whose audio is on this iPhone; its text is readable either way.
    private var audioHere: Bool { item.fileState == "here" }

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            if voice, audioHere, let url = tracks.fileURL(item) {
                Button {
                    player.toggle(item.id, url: url)
                } label: {
                    Image(systemName: player.playing == item.id ? "stop.circle.fill" : "play.circle.fill")
                        .font(.title2)
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("\(identifier)-play")
                .accessibilityLabel(player.playing == item.id ? "Anhalten" : "Abspielen")
            } else if voice {
                Image(systemName: "waveform")
                    .font(.title3)
                    .foregroundStyle(.secondary)
                    .frame(width: 44, height: 44)
                    .accessibilityHidden(true)
            } else {
                Image(systemName: "note.text")
                    .font(.title3)
                    .foregroundStyle(.secondary)
                    .frame(width: 44, height: 44)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(text)
                    .font(.callout)
                    .foregroundStyle(item.text == nil ? .secondary : .primary)
                    .lineLimit(editing ? nil : 3)
                    .accessibilityIdentifier("\(identifier)-text")
                if voice && !audioHere {
                    PendingFile(sync: sync, item: item)
                        .accessibilityIdentifier("\(identifier)-file")
                }
                if editing {
                    HStack(spacing: 14) {
                        Button("Bearbeiten") { media.note = .edit(item) }
                            .accessibilityIdentifier("\(identifier)-edit")
                        if voice && audioHere && !item.transcribed {
                            if tracks.transcribing.contains(item.id) {
                                ProgressView()
                            } else {
                                Button("In Text umwandeln") { Task { await tracks.transcribe(id: item.id) } }
                                    .accessibilityIdentifier("\(identifier)-transcribe")
                            }
                        }
                        Button("Löschen", role: .destructive) { tracks.confirmDelete = item }
                            .accessibilityIdentifier("\(identifier)-delete")
                    }
                    .font(.footnote.weight(.semibold))
                    .buttonStyle(.borderless)
                }
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(identifier)
    }

    private var text: String {
        let time = item.timeMs.map(TracksController.time).map { "\($0) · " } ?? ""
        if let text = item.text, !text.isEmpty { return text }
        return "\(time)Sprachnotiz"
    }
}

/// What stands in place of a photo or the audio of a voice note whose file is
/// not on this iPhone: progress while it comes, "Jetzt laden" on mobile data
/// with the switch off, or why it cannot come.
struct PendingFile: View {
    @ObservedObject var sync: SyncController
    let item: MediaItem

    var body: some View {
        switch item.fileState {
        case "on_demand", "fetching":
            if sync.waitsForTap(item) {
                Button(SyncTexts.loadNow) { sync.fetchNow(item) }
                    .font(.footnote.weight(.semibold))
                    .buttonStyle(.borderless)
                    .accessibilityIdentifier("load-now-\(item.id)")
            } else {
                ProgressView()
                    .accessibilityLabel(item.kind == "photo" ? "Foto wird geholt …" : "Sprachnotiz wird geholt …")
            }
        case "not_uploaded":
            note(item.kind == "photo" ? SyncTexts.photoNotUploaded : SyncTexts.voiceNotUploaded)
        default:
            note(SyncTexts.fileMissing)
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
    }
}
