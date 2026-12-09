import SwiftUI

/// "Unterwegs-Daten": which figures the tiles of a trip show, up to six, and in
/// which order. On top the chosen ones, with a handle to drag; below the others.
/// Every change is stored at once.
struct TripTilesPage: View {
    @ObservedObject var trip: TripController

    var body: some View {
        List {
            Section {
                ForEach(trip.tiles, id: \.self) { tile in
                    choice(tile, chosen: true)
                }
                .onMove { from, to in trip.tiles.move(fromOffsets: from, toOffset: to) }
            } header: {
                Text("Bis zu sechs auswählen, ziehen zum Sortieren.")
            }
            Section {
                if full {
                    Text("Sechs Plätze sind belegt.")
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                        .accessibilityIdentifier("trip-full")
                }
                ForEach(others, id: \.self) { tile in
                    choice(tile, chosen: false)
                }
            }
            Section {
                Button("Voreinstellung") { trip.tiles = TripTile.defaults }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("trip-defaults")
            }
        }
        .listStyle(.plain)
        // Always sorting: the handles of the chosen rows show without "Bearbeiten".
        .environment(\.editMode, .constant(.active))
        .navigationTitle("Unterwegs-Daten")
        .navigationBarTitleDisplayMode(.inline)
    }

    /// All six places are taken.
    private var full: Bool {
        trip.tiles.count >= TripTile.maxCount
    }

    /// The tiles not chosen, in the order of the choice.
    private var others: [TripTile] {
        TripTile.allCases.filter { !trip.tiles.contains($0) }
    }

    /// One tile: a tap takes it or leaves it out. A button of its own, not a tap
    /// on the row: a list in edit mode does not pass those on.
    private func choice(_ tile: TripTile, chosen: Bool) -> some View {
        Button {
            toggle(tile)
        } label: {
            HStack(spacing: ZG.Space.s3) {
                Image(systemName: chosen ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(chosen ? ZG.Color.accent : ZG.Color.muted)
                    .accessibilityHidden(true)
                Text(tile.title)
                    .foregroundStyle(chosen ? ZG.Color.text : ZG.Color.muted)
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // The last chosen one stays; with six chosen the others wait.
        .disabled(chosen ? trip.tiles.count <= 1 : full)
        .accessibilityIdentifier("trip-choice-\(tile.rawValue)")
        .accessibilityValue(chosen ? "gewählt" : "")
    }

    private func toggle(_ tile: TripTile) {
        if let index = trip.tiles.firstIndex(of: tile) {
            guard trip.tiles.count > 1 else { return }
            trip.tiles.remove(at: index)
        } else if !full {
            trip.tiles.append(tile)
        }
    }
}
