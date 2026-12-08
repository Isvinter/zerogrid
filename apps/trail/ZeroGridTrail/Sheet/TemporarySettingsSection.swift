import SwiftUI

// TEMPORARY until task 6 of the UI round (milestone 4) puts these controls into
// pages of the tab "Einstellungen": the map lost its bar (Sommer/Winter,
// Hell/Dunkel, the sliders) and its "…" menu, and as the content of that tab
// they stay reachable meanwhile, with their identifiers and what they do
// unchanged. Task 6 deletes this file.

/// The controls of the old bar above the map and of its "…" menu.
struct TemporarySettingsSection: View {
    @ObservedObject var controller: MapController
    @ObservedObject var recording: RecordingController
    /// Opens the settings ("Konto", "Verbindungen").
    let settings: () -> Void
    @AppStorage(DeviationAlert.soundKey) private var deviationSound = true
    @AppStorage(TurnAnnouncer.notificationsKey) private var turnNotifications = false
    @AppStorage(TurnAnnouncer.speechKey) private var turnSpeech = false
    @AppStorage(MediaController.saveToLibraryKey) private var savePhotosToLibrary = true

    var body: some View {
        Section {
            HStack(spacing: 8) {
                HStack(spacing: 0) {
                    baseButton("Sommer", .summer, identifier: "base-summer")
                    baseButton("Winter", .winter, identifier: "base-winter")
                }
                .panelBackground(in: RoundedRectangle(cornerRadius: 10))
                HStack(spacing: 0) {
                    lookButton("Hell", dark: false, identifier: "look-light")
                    lookButton("Dunkel", dark: true, identifier: "look-dark")
                }
                .panelBackground(in: RoundedRectangle(cornerRadius: 10))
            }
            if controller.base == .winter {
                HStack {
                    Text("Hangneigung")
                        .font(.callout)
                    Slider(value: $controller.slopeOpacity, in: 0...1)
                        .accessibilityIdentifier("slope-opacity")
                        .accessibilityLabel("Hangneigung")
                }
            }
            if controller.dark {
                HStack {
                    Text("Relief")
                        .font(.callout)
                    Slider(value: $controller.reliefStrength, in: 0...1)
                        .accessibilityIdentifier("relief-strength")
                        .accessibilityLabel("Relief")
                }
            }
            Toggle("Signalton bei Abweichung", isOn: $deviationSound)
                .accessibilityIdentifier("deviation-sound")
            Toggle("Abbiegehinweise als Mitteilung", isOn: $turnNotifications)
                .accessibilityIdentifier("turn-notifications")
            Toggle("Abbiegehinweise ansagen", isOn: $turnSpeech)
                .accessibilityIdentifier("turn-speech")
            Picker("Rast nach", selection: $recording.restDwellMin) {
                ForEach(RecordingController.restDwellChoices, id: \.self) { Text("\($0) min").tag($0) }
            }
            .pickerStyle(.menu)
            .accessibilityIdentifier("rest-dwell")
            Picker("Rastumkreis", selection: $recording.restRadiusM) {
                ForEach(RecordingController.restRadiusChoices, id: \.self) { Text("\($0) m").tag($0) }
            }
            .pickerStyle(.menu)
            .accessibilityIdentifier("rest-radius")
            Picker("Drosseln bei Rast", selection: $recording.throttle) {
                ForEach(RestThrottle.allCases, id: \.self) { Text($0.name).tag($0) }
            }
            .pickerStyle(.menu)
            .accessibilityIdentifier("rest-throttle")
            Toggle("Fotos auch in der Mediathek sichern", isOn: $savePhotosToLibrary)
                .accessibilityIdentifier("save-photos-to-library")
            OpenSettingsButton(action: settings)
        } header: {
            Text("Karte und Einstellungen")
        }
    }

    private func baseButton(_ title: String, _ base: MapBase, identifier: String) -> some View {
        let selected = controller.base == base
        return segment(title, selected: selected, identifier: identifier) {
            if !selected { controller.show(base) }
        }
    }

    private func lookButton(_ title: String, dark: Bool, identifier: String) -> some View {
        segment(title, selected: controller.dark == dark, identifier: identifier) {
            controller.setDark(dark)
        }
    }

    private func segment(
        _ title: String, selected: Bool, identifier: String, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(title)
                .font(.callout.weight(selected ? .semibold : .regular))
                .foregroundStyle(selected ? ZG.Color.onAccent : Color.primary)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
                .background(selected ? ZG.Color.accent : Color.clear, in: RoundedRectangle(cornerRadius: 10))
        }
        // In a row of a list: each segment takes its own taps, not the whole row.
        .buttonStyle(.plain)
        .accessibilityIdentifier(identifier)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
