import SwiftUI

/// "Touren": the recorded tours, newest first. A tap opens a row with
/// "Ansehen", "An Base senden" and "Löschen"; a tour an account synchronises
/// has no "An Base senden" here (`SendRule`).
struct ToursList: View {
    @ObservedObject var tracks: TracksController
    @ObservedObject var transfer: TransferController
    /// Opens the page "Statistik".
    let showStatistics: () -> Void
    /// The row that is open, by the id of its tour.
    @State private var expanded: String?
    /// The tour to delete, once the user agrees.
    @State private var deleting: TrackSummary?

    var body: some View {
        List {
            Button(action: showStatistics) {
                Label("Statistik", systemImage: "chart.bar")
                    .frame(maxWidth: .infinity, minHeight: 44)
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("stats-open")
            SendNewToursButton(transfer: transfer, tracks: tracks.tracks)
            // After "Neue an Base senden" its summary already says why it stopped.
            if transfer.summaryText == nil {
                TransferMessageLine(transfer: transfer)
            }
            if tracks.tracks.isEmpty {
                Text("Noch keine Touren")
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityIdentifier("tracks-empty")
            }
            ForEach(Array(tracks.tracks.enumerated()), id: \.element.id) { index, track in
                row(track, number: index + 1)
            }
        }
        .listStyle(.plain)
        // A tour that went (deleted here or elsewhere) leaves no row open.
        .onChange(of: tracks.tracks.map(\.id)) { ids in
            if let open = expanded, !ids.contains(open) { expanded = nil }
        }
        .modifier(DeleteTourAlert(tracks: tracks, track: $deleting))
        .onAppear {
            tracks.refresh()
            // Base is asked only about tours that wait for an answer there.
            Task {
                await transfer.refreshNow()
                await transfer.listOpened()
            }
        }
    }

    /// The head of the row; below it, its state at Base and at the server, which
    /// stand apart from the head so that the tests find them by themselves.
    private func row(_ track: TrackSummary, number: Int) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            ExpandableRow(
                expanded: expanded == track.id,
                toggle: { expanded = expanded == track.id ? nil : track.id },
                identifier: "track-row-\(number)"
            ) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(TracksController.title(track))
                        .foregroundStyle(ZG.Color.text)
                    Text(meta(track))
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                }
            } actions: {
                Button("Ansehen") { tracks.open(track) }
                    .buttonStyle(ZGButtonStyle(.primary, compact: true))
                    .accessibilityIdentifier("track-open-\(number)")
                // The list does not know whether the points of a tour of the account are
                // here yet; for one whose are not, the core refuses and says so.
                if SendRule.sendsFromRow(sync: track.sync) {
                    Button("An Base senden") { transfer.sendTapped(track) }
                        .disabled(transfer.sendLocked)
                        .accessibilityIdentifier("track-send-\(number)")
                }
                Button("Löschen") { deleting = track }
                    .buttonStyle(ZGButtonStyle(.danger, compact: true))
                    .accessibilityIdentifier("track-delete-\(number)")
            }
            HStack(spacing: 8) {
                TransferStatusLabel(transfer: transfer, trackId: track.id, sync: track.sync)
                SyncBadge(state: track.sync, trackId: track.id)
            }
            if transfer.sendingTrack == track.id {
                SendProgressView(transfer: transfer)
            }
        }
    }

    private func meta(_ track: TrackSummary) -> String {
        var parts = [Activity.name(track.activity)]
        if track.name != nil { parts.append(TracksController.date(track.startedMs)) }
        parts.append(Format.distance(track.distanceM))
        if let ascent = track.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        return parts.joined(separator: " · ")
    }
}
