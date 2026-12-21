import SwiftUI

/// One recorded track, while the map shows it: its numbers, its sections
/// with their photos and notes, and renaming, sharing as GPX and deleting.
/// Photos and notes are changed only while "Wegpunkte setzen" is off; photos
/// are chosen and deleted either way.
struct TrackDetailView: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var media: MediaController
    @ObservedObject var transfer: TransferController
    @ObservedObject var sync: SyncController
    let track: TrackView
    /// Opens "Senden an …".
    let sendTo: (SendWhat) -> Void
    @StateObject private var player = VoicePlayer()
    @State private var renaming = false
    @State private var deleting: TrackSummary?
    @State private var name = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Button {
                    tracks.close()
                } label: {
                    Label("Touren", systemImage: "chevron.left")
                }
                .accessibilityIdentifier("track-back")
                Spacer()
            }
            Text(TracksController.title(track.summary))
                .font(.headline)
                .accessibilityIdentifier("track-title")
            if let from = track.summary.takenFrom { origin(from) }
            // A tour of the account whose points are still at the server: no line on the map yet.
            if pointsMissing {
                HStack(spacing: 8) {
                    ProgressView()
                    Text(SyncTexts.trackFetching)
                        .foregroundStyle(.secondary)
                }
                .font(.callout)
                .accessibilityIdentifier("track-fetching")
            }
            VStack(spacing: 4) {
                ForEach(pointsMissing ? summaryRows : TourFacts.rows(track), id: \.0) { row in
                    factRow(row)
                }
            }
            .font(.callout)
            // The extra load counts only where a section has an activity with an energy model.
            if track.energy.asksLoad {
                LoadField(text: $tracks.loadText, error: tracks.loadError, id: "track-load") { on in
                    tracks.loadFocus(on)
                }
                .font(.callout)
                // Hidden with the keyboard up ("Körperdaten fehlen", another tab): stored all the same.
                .onDisappear { tracks.loadFieldGone() }
            }
            if let permission = tracks.blocked {
                PermissionNotice(permission: permission) { tracks.blocked = nil }
            }
            // With one section and nothing to it, its numbers are those above.
            if track.sections.count > 1 || tracks.editing || !track.media.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("Abschnitte")
                            .font(.subheadline.weight(.semibold))
                        Spacer(minLength: 0)
                        if hasPhoto && !tracks.choosingPhotos {
                            Button("Auswählen") { tracks.startChoosing() }
                                .font(.footnote.weight(.semibold))
                                .buttonStyle(.borderless)
                                .accessibilityIdentifier("photos-choose")
                        }
                    }
                    wholeTour
                    ForEach(track.sections, id: \.index) { section in
                        let index = Int(section.index)
                        SectionRow(tracks: tracks, section: section, energy: TourFacts.sectionEnergy(track, section))
                        MediaList(
                            tracks: tracks, media: media, sync: sync, player: player, trackId: track.summary.id,
                            items: TracksController.media(of: track, section: index), section: index,
                            editing: tracks.editing && tracks.selectedSection == .track(index))
                    }
                }
            }
            // Sending and exporting do not lock each other.
            SendTourButton(transfer: transfer, track: track.summary, blocked: pointsMissing)
            Button {
                sendTo(SendWhat(track, title: TracksController.title(track.summary)))
            } label: {
                SendToLabel()
                    .frame(maxWidth: .infinity, minHeight: 56)
            }
            .buttonStyle(ZGButtonStyle())
            .disabled(pointsMissing)
            .accessibilityIdentifier("track-send-to")
            Button {
                Task { await tracks.exportTour() }
            } label: {
                HStack(spacing: 8) {
                    if tracks.exporting {
                        ProgressView()
                        Text("Paket wird gebaut …")
                    } else {
                        Label("Tour exportieren", systemImage: "shippingbox")
                    }
                }
                .frame(maxWidth: .infinity, minHeight: 56)
            }
            .buttonStyle(ZGButtonStyle())
            .disabled(tracks.exporting || pointsMissing)
            .accessibilityIdentifier("tour-export")
            if let file = tracks.shareFile {
                ShareLink(item: file) {
                    Label("Als GPX teilen", systemImage: "square.and.arrow.up")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("track-share")
            }
            HStack {
                Button("Umbenennen") {
                    name = track.summary.name ?? ""
                    renaming = true
                }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("track-rename")
                Spacer()
                Button("Löschen", role: .destructive) { deleting = track.summary }
                    .buttonStyle(ZGButtonStyle(.danger))
                    .accessibilityIdentifier("track-delete")
            }
        }
        .onDisappear { player.stop() }
        .sheet(
            isPresented: Binding(
                get: { tracks.exportFile != nil }, set: { if !$0 { tracks.finishExport() } }),
            onDismiss: { tracks.finishExport() }
        ) {
            if let file = tracks.exportFile {
                ShareSheet(items: [file]) { tracks.finishExport() }
                    .liveBarAbove()
                    .presentationDetents([.medium, .large])
                    .ignoresSafeArea()
                    .openPage(.input)
            }
        }
        .alert("Track umbenennen", isPresented: $renaming) {
            TextField("Name des Tracks", text: $name)
            Button("Umbenennen") { tracks.rename(track.summary, to: name) }
            Button("Abbrechen", role: .cancel) {}
        }
        .modifier(DeleteTourAlert(tracks: tracks, track: $deleting))
    }

    /// One row of the figures. "Energie" without body data is a button to the page "Körperdaten".
    @ViewBuilder private func factRow(_ row: (String, String)) -> some View {
        if row.0 == TourFacts.energyLabel && track.energy.status == "no_body" {
            Button {
                tracks.onWantsBody?()
            } label: {
                HStack {
                    Text(row.0)
                        .foregroundStyle(.secondary)
                    Spacer()
                    Text(row.1)
                    Image(systemName: "chevron.right")
                        .font(.footnote)
                }
                .foregroundStyle(ZG.Color.accent)
                .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("track-energy-body")
        } else if row.0 == TourFacts.energyLabel {
            HStack {
                Text(row.0)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(row.1)
                    .monospacedDigit()
                    .accessibilityIdentifier("track-energy")
            }
        } else {
            HStack {
                Text(row.0)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(row.1)
                    .monospacedDigit()
            }
        }
    }

    /// A tour taken over from a message: whose it was, and whether it counts as an own one.
    @ViewBuilder private func origin(_ name: String) -> some View {
        Text(verbatim: MessageTexts.takenFrom(name))
            .font(.callout)
            .foregroundStyle(ZG.Color.muted)
            .accessibilityIdentifier("track-origin")
        Toggle(
            MessageTexts.countsInStats,
            isOn: Binding(get: { tracks.countsInStats }, set: { tracks.setCountsInStats($0) })
        )
        .tint(ZG.Color.accent)
        .frame(minHeight: 44)
        .accessibilityIdentifier("track-counts")
    }

    /// "Ganze Tour": photos and notes that belong to no section.
    @ViewBuilder private var wholeTour: some View {
        let items = TracksController.media(of: track, section: nil)
        if !items.isEmpty || tracks.editing {
            HStack {
                Text("Ganze Tour")
                    .font(.callout.weight(.semibold))
                    .accessibilityIdentifier("whole-tour")
                Spacer(minLength: 0)
                if tracks.editing && !tracks.untranscribed.isEmpty {
                    Button("Alle umwandeln") { Task { await tracks.transcribeAll() } }
                        .font(.footnote.weight(.semibold))
                        .buttonStyle(.borderless)
                        .accessibilityIdentifier("transcribe-all")
                }
            }
            .padding(.horizontal, 6)
            MediaList(
                tracks: tracks, media: media, sync: sync, player: player, trackId: track.summary.id, items: items,
                section: nil, editing: tracks.editing)
        }
    }

    private var pointsMissing: Bool { TracksController.pointsMissing(track) }
    private var hasPhoto: Bool { track.media.contains { $0.kind == "photo" } }

    /// What a tour shows while its points are still at the server: only what the summary has.
    private var summaryRows: [(String, String)] {
        let summary = track.summary
        var rows = [
            ("Aktivität", Activity.name(summary.activity)),
            ("Start", TracksController.date(summary.startedMs)),
            ("Distanz", Format.distance(summary.distanceM)),
            ("In Bewegung", Format.hours(summary.movingS)),
            ("Gesamtzeit", Format.hours(track.elapsedS)),
        ]
        if let ascent = summary.ascentM { rows.append(("Aufstieg", Format.elevation(ascent))) }
        if let descent = track.descentM { rows.append(("Abstieg", Format.elevation(descent))) }
        if let top = track.maxEleM { rows.append(("Höchster Punkt", Format.elevation(top))) }
        // The energy needs no points.
        rows += TourFacts.energyRows(track.energy)
        return rows
    }
}

/// "Track löschen?", for the tour and for its row in the list. A tour of the
/// account goes on every device of the account.
struct DeleteTourAlert: ViewModifier {
    @ObservedObject var tracks: TracksController
    /// The tour asked about; nil while the question is not open.
    @Binding var track: TrackSummary?

    func body(content: Content) -> some View {
        content.alert(
            "Track löschen?",
            isPresented: Binding(get: { track != nil }, set: { if !$0 { track = nil } }),
            presenting: track
        ) { track in
            Button("Löschen", role: .destructive) { tracks.delete(track) }
            Button("Abbrechen", role: .cancel) {}
        } message: { track in
            // Without an account (`sync` empty) it goes from this iPhone only.
            if !track.sync.isEmpty {
                Text("Mit Konto wird er auf allen Geräten gelöscht.")
            }
        }
    }
}

/// One section of a track: its activity, its time and numbers. A tap chooses it
/// (and turns "Wegpunkte setzen" off); then the activity is a menu, not for a rest.
private struct SectionRow: View {
    @ObservedObject var tracks: TracksController
    let section: TrackSection
    /// "ca. 120 kcal" stands in a line of its own under the numbers, which are long enough already;
    /// nil for a rest and a section without a value.
    let energy: String?

    private var id: Int { Int(section.index) }
    private var chosen: Bool { tracks.selectedSection == .track(id) }

    var body: some View {
        VStack(alignment: .trailing, spacing: 2) {
            line
            if let energy, !section.rest {
                Text(energy)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("section-\(id)-energy")
            }
        }
        .font(.callout)
        .lineLimit(1)
        .minimumScaleFactor(0.7)
        .padding(.vertical, 4)
        .padding(.horizontal, 6)
        .background(
            chosen ? Color(TrackOverlay.selectedColor).opacity(0.3) : Color.clear,
            in: RoundedRectangle(cornerRadius: 8))
        .contentShape(Rectangle())
        .onTapGesture { tracks.select(chosen ? nil : .track(id)) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("section-\(id)")
        .accessibilityValue(chosen ? "gewählt" : "")
        .accessibilityAddTraits(.isButton)
    }

    /// Activity, time and numbers in one line.
    private var line: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if section.rest {
                Text("Rast \(TracksController.time(section.startMs))–\(TracksController.time(section.endMs))")
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("section-\(id)-title")
                Spacer(minLength: 0)
            } else {
                if tracks.editing {
                    Menu {
                        ForEach(Activity.all, id: \.self) { choice in
                            Button(Activity.name(choice)) {
                                tracks.setSectionActivity(index: id, activity: choice)
                            }
                            .accessibilityIdentifier("section-\(id)-\(choice)")
                        }
                    } label: {
                        Text("\(Activity.name(section.activity)) ▾")
                            .fontWeight(.semibold)
                    }
                    .accessibilityIdentifier("section-\(id)-activity")
                } else {
                    Text(Activity.name(section.activity))
                        .fontWeight(.semibold)
                        .accessibilityIdentifier("section-\(id)-name")
                }
                Text("\(TracksController.time(section.startMs))–\(TracksController.time(section.endMs))")
                    .foregroundStyle(.secondary)
                Spacer(minLength: 0)
                Text(numbers)
                    .monospacedDigit()
                    .accessibilityIdentifier("section-\(id)-numbers")
            }
        }
    }

    private var numbers: String {
        var parts = [Format.distance(section.distanceM), Format.hours(section.movingS)]
        if let ascent = section.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        return parts.joined(separator: " · ")
    }
}
