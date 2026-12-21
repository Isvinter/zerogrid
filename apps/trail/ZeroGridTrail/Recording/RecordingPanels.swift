import SwiftUI

/// The activities as chips in two rows, so that the names stay readable on a narrow phone.
struct ActivityChips: View {
    let selected: String
    let choose: (String) -> Void

    var body: some View {
        let rows = [Array(Activity.all.prefix(3)), Array(Activity.all.dropFirst(3))]
        ForEach(rows, id: \.self) { row in
            HStack(spacing: 8) {
                ForEach(row, id: \.self) { choice in chip(choice) }
            }
        }
    }

    private func chip(_ choice: String) -> some View {
        let isSelected = choice == selected
        return Button {
            choose(choice)
        } label: {
            Text(Activity.name(choice))
                .font(.callout.weight(isSelected ? .semibold : .regular))
                .foregroundStyle(isSelected ? ZG.Color.onAccent : Color.primary)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
                .frame(maxWidth: .infinity, minHeight: 36)
                .tileBackground(
                    in: RoundedRectangle(cornerRadius: 10), fill: isSelected ? ZG.Color.accent : nil)
        }
        .accessibilityIdentifier("activity-\(choice)")
        .accessibilityValue(isSelected ? "gewählt" : "")
    }
}

/// After the record button: a tap on an activity starts the recording.
struct StartRecordingPanel: View {
    @ObservedObject var recording: RecordingController

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Aufnahme starten")
                .font(.headline)
            ActivityChips(selected: recording.lastActivity) { recording.start(activity: $0) }
            HStack {
                Button("Abbrechen") { recording.cancelStart() }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("start-cancel")
                Spacer()
            }
        }
        .padding(12)
        .frame(maxWidth: 480)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("start-recording")
    }
}

/// After "Beenden": keep the track or discard it. The activities are those of its sections.
struct SaveTrackPanel: View {
    @ObservedObject var recording: RecordingController
    let track: TrackSummary
    @State private var confirmingDiscard = false
    /// Kept while asking whether to discard.
    @State private var name: String
    /// The extra load in kg as typed; kept while asking whether to discard and after a refusal.
    @State private var load: String
    /// The packing list counts; every question starts with it on.
    @State private var countPack = true
    @FocusState private var typing: Bool

    init(recording: RecordingController, track: TrackSummary) {
        self.recording = recording
        self.track = track
        _name = State(initialValue: recording.proposedName)
        _load = State(initialValue: recording.proposedLoad)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(confirmingDiscard ? "Track verwerfen?" : "Track speichern?")
                .font(.headline)
            TextField("Name", text: $name)
                .textFieldStyle(.roundedBorder)
                .submitLabel(.done)
                .focused($typing)
                .onSubmit { typing = false }
                .accessibilityIdentifier("save-track-name")
            Text(Format.distance(track.distanceM))
                .font(.callout)
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("save-track-distance")
            if recording.asksLoad {
                if let pack = recording.packLoad {
                    packRows(pack)
                } else {
                    LoadField(text: $load, error: recording.loadError, id: "save-track-load")
                }
            }
            if confirmingDiscard {
                if recording.endedMediaCount > 0 {
                    Text("Verwerfen löscht auch \(recording.endedMediaCount) Fotos und Notizen.")
                        .font(.callout)
                        .accessibilityIdentifier("discard-media-warning")
                }
                HStack {
                    Button("Abbrechen") { confirmingDiscard = false }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("discard-cancel")
                    Spacer()
                    Button("Verwerfen", role: .destructive) { recording.discard() }
                        .buttonStyle(ZGButtonStyle(.danger))
                        .accessibilityIdentifier("discard-confirm")
                }
            } else {
                HStack {
                    Button("Verwerfen") { confirmingDiscard = true }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("track-discard")
                    Spacer()
                    Button("Speichern") { recording.save(name: name, load: load, countPack: countPack) }
                        .buttonStyle(ZGButtonStyle(.primary))
                        .accessibilityIdentifier("track-save")
                }
            }
        }
        .padding(12)
        .frame(maxWidth: 480)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("save-track")
    }

    /// The packing list's weight, the field for the rest and the sum that is stored; errors below the sum.
    @ViewBuilder
    private func packRows(_ pack: PackLoad) -> some View {
        VStack(alignment: .leading, spacing: ZG.Space.s1) {
            HStack(spacing: ZG.Space.s2) {
                Text(pack.title)
                    .foregroundStyle(ZG.Color.text)
                    .lineLimit(2)
                Spacer(minLength: ZG.Space.s2)
                Text(pack.weightText)
                    .monospacedDigit()
                    .foregroundStyle(countPack ? ZG.Color.text : ZG.Color.muted)
                    .accessibilityIdentifier("save-track-pack-weight")
                Toggle("", isOn: $countPack)
                    .labelsHidden()
                    .accessibilityLabel("Packliste mitzählen")
                    .accessibilityIdentifier("save-track-pack-toggle")
            }
            if let missing = pack.missingText {
                Text(missing)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("save-track-pack-missing")
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("save-track-pack")
        LoadField(text: $load, error: nil, id: "save-track-load", hint: "zusätzlich zur Packliste")
        Divider()
        VStack(alignment: .leading, spacing: ZG.Space.s1) {
            HStack {
                Text("Zusammen")
                    .foregroundStyle(ZG.Color.text)
                Spacer(minLength: ZG.Space.s2)
                Text(pack.totalText(typed: load, counted: countPack))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.text)
                    .accessibilityIdentifier("save-track-total")
            }
            if let error = recording.loadError {
                Text(error)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("save-track-total-error")
            }
        }
    }
}
