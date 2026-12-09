import SwiftUI

/// "Kartendarstellung": Sommer or Winter, Hell or Dunkel; the slope shading
/// with Winter, the relief with Dunkel. Hell and Dunkel stay a choice by hand.
struct MapLookPage: View {
    @ObservedObject var controller: MapController

    var body: some View {
        List {
            Section {
                SegmentedBar(
                    [(MapBase.summer, "Sommer"), (MapBase.winter, "Winter")],
                    selection: Binding(
                        get: { controller.base },
                        set: { base in if base != controller.base { controller.show(base) } }),
                    identifier: { $0 == .summer ? "base-summer" : "base-winter" })
                if controller.base == .winter {
                    HStack {
                        Text("Hangneigung")
                            .font(.callout)
                        Slider(value: $controller.slopeOpacity, in: 0...1)
                            .accessibilityIdentifier("slope-opacity")
                            .accessibilityLabel("Hangneigung")
                    }
                }
            }
            Section {
                SegmentedBar(
                    [(false, "Hell"), (true, "Dunkel")],
                    selection: Binding(get: { controller.dark }, set: { controller.setDark($0) }),
                    identifier: { $0 ? "look-dark" : "look-light" })
                if controller.dark {
                    HStack {
                        Text("Relief")
                            .font(.callout)
                        Slider(value: $controller.reliefStrength, in: 0...1)
                            .accessibilityIdentifier("relief-strength")
                            .accessibilityLabel("Relief")
                    }
                }
            }
        }
        .listStyle(.plain)
        .navigationTitle("Kartendarstellung")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// "Navigation": the signal when the way is left and how turns are told.
struct NavigationPage: View {
    @AppStorage(DeviationAlert.soundKey) private var deviationSound = true
    @AppStorage(TurnAnnouncer.notificationsKey) private var turnNotifications = false
    @AppStorage(TurnAnnouncer.speechKey) private var turnSpeech = false

    var body: some View {
        List {
            Toggle("Signalton bei Abweichung", isOn: $deviationSound)
                .accessibilityIdentifier("deviation-sound")
            Toggle("Abbiegehinweise als Mitteilung", isOn: $turnNotifications)
                .accessibilityIdentifier("turn-notifications")
            Toggle("Abbiegehinweise ansagen", isOn: $turnSpeech)
                .accessibilityIdentifier("turn-speech")
        }
        .listStyle(.plain)
        .navigationTitle("Navigation")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// "Aufzeichnung": when a stop counts as a rest, how the GPS is throttled
/// then, and whether photos go to the library too.
struct RecordingPage: View {
    @ObservedObject var recording: RecordingController
    @AppStorage(MediaController.saveToLibraryKey) private var savePhotosToLibrary = true

    var body: some View {
        List {
            Section {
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
            }
            Section {
                Toggle("Fotos auch in der Mediathek sichern", isOn: $savePhotosToLibrary)
                    .accessibilityIdentifier("save-photos-to-library")
            }
        }
        .listStyle(.plain)
        .navigationTitle("Aufzeichnung")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// "Über ZeroGrid": the version and where the map data come from.
struct AboutPage: View {
    @ObservedObject var regions: RegionsController

    /// "Version 1.2 (34)", from the bundle.
    static var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "–"
        let build = info?["CFBundleVersion"] as? String ?? "–"
        return "Version \(short) (\(build))"
    }

    var body: some View {
        List {
            Section {
                Text(Self.version)
                    .monospacedDigit()
                    .accessibilityIdentifier("about-version")
            }
            Section("Kartendaten") {
                // The lines of the active regions; without a region the source of all of them.
                ForEach(attribution, id: \.self) { line in
                    Text(line)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .listStyle(.plain)
        .navigationTitle("Über ZeroGrid")
        .navigationBarTitleDisplayMode(.inline)
    }

    private var attribution: [String] {
        regions.attribution.isEmpty ? ["© OpenStreetMap-Mitwirkende (ODbL)"] : regions.attribution
    }
}
