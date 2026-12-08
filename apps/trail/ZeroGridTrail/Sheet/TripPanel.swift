import SwiftUI

/// "Unterwegs" at the half step: the chosen figures of the recording or the
/// guidance as tiles; during a recording also its activity, the rest, pause and end.
struct TripPanel: View {
    @ObservedObject var trip: TripController
    @ObservedObject var recording: RecordingController
    @ObservedObject var guide: GuideController
    @ObservedObject var sheet: SheetModel

    private let columns = Array(repeating: GridItem(.flexible(), spacing: 7), count: 3)

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s3) {
            if recording.active {
                activityMenu
            }
            LazyVGrid(columns: columns, spacing: 7) {
                ForEach(trip.tiles, id: \.self) { tile in
                    let text = tile.text(trip.info, now: trip.now, zone: .current)
                    Tile(label: tile.title, value: text.value, unit: text.unit)
                        .accessibilityIdentifier("trip-tile-\(tile.rawValue)")
                        .accessibilityValue(text.value)
                }
                // The places of missing tiles stay empty, at the height of a tile.
                ForEach(trip.tiles.count..<max(TripTile.maxCount, trip.tiles.count), id: \.self) { _ in
                    Tile(label: " ", value: " ", unit: "")
                        .hidden()
                }
            }
            HStack {
                Spacer()
                Button("Anpassen") { sheet.openSettings(.tripTiles) }
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.accent)
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("trip-customize")
            }
            if recording.active {
                if recording.info.resting {
                    HStack(spacing: 6) {
                        Image(systemName: "cup.and.saucer")
                            .accessibilityHidden(true)
                        Text(recording.throttle == .off ? "Rast" : "Rast – GPS gedrosselt")
                            .accessibilityIdentifier("rest-hint")
                    }
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                }
                HStack(spacing: ZG.Space.s2) {
                    Button {
                        recording.paused ? recording.resume() : recording.pause()
                    } label: {
                        Text(recording.paused ? "Weiter" : "Pause")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("recording-pause")
                    Button {
                        recording.stop()
                    } label: {
                        Text("Beenden")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("recording-stop")
                }
            } else if guide.active {
                Button {
                    guide.toggle()
                } label: {
                    Text("Führen beenden")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("trip-guide-stop")
            }
        }
    }

    /// "Wandern ▾": a new section with another activity.
    private var activityMenu: some View {
        Menu {
            ForEach(Activity.all, id: \.self) { choice in
                Button {
                    recording.switchActivity(choice)
                } label: {
                    if choice == recording.activity {
                        Label(Activity.name(choice), systemImage: "checkmark")
                    } else {
                        Text(Activity.name(choice))
                    }
                }
                .accessibilityIdentifier("switch-\(choice)")
            }
        } label: {
            Text("\(Activity.name(recording.activity)) ▾")
                .font(.callout.weight(.semibold))
        }
        .accessibilityIdentifier("recording-activity")
    }
}
