import SwiftUI

/// The state of a tour at Base; only with pairing, and for a tour an account
/// synchronises only what a direct send left behind (`SendRule`). In the tour
/// (`detail`) an incomplete one says how many photos or notes Base did not take.
struct TransferStatusLabel: View {
    @ObservedObject var transfer: TransferController
    let trackId: String
    /// `TrackSummary.sync` of the tour.
    var sync = ""
    var detail = false

    var body: some View {
        let info = transfer.states[trackId]
        if transfer.base != nil, SendRule.showsStatus(info?.status, sync: sync) {
            Label(TransferMessages.status(info, detail: detail), systemImage: Self.icon(info?.status))
                .font(.footnote)
                .foregroundStyle(Self.attention(info?.status) ? Color.orange : Color.secondary)
                .accessibilityIdentifier("send-status-\(trackId)")
        }
    }

    private static func icon(_ status: String?) -> String {
        switch status {
        case "sent": return "checkmark.circle"
        case "incomplete", "waiting", "deleted_in_base": return "exclamationmark.circle"
        case "updates": return "arrow.triangle.2.circlepath"
        default: return "circle.dashed"
        }
    }

    /// The states that ask for something: answer in Base, or look at what is missing.
    private static func attention(_ status: String?) -> Bool {
        ["incomplete", "waiting", "deleted_in_base"].contains(status ?? "")
    }
}

/// What the send that runs is doing, and "Abbrechen".
struct SendProgressView: View {
    @ObservedObject var transfer: TransferController
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // With the large sizes of accessibility, text and button one above the other.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            VStack(alignment: .leading, spacing: 4) {
                if let progress = transfer.progress, progress.phase == "uploading", progress.totalBytes > 0 {
                    ProgressView(value: Double(TransferMessages.percent(progress)), total: 100)
                } else {
                    ProgressView()
                }
                Text(transfer.progressText ?? "Wird mit Base abgeglichen …")
                    .font(.footnote)
                    .fixedSize(horizontal: false, vertical: true)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("send-progress")
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("Abbrechen") { transfer.cancel() }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("send-cancel")
        }
        .frame(minHeight: 56)
    }
}

/// "An Base senden" in the tour, above "Tour exportieren"; while it is sent, its progress.
/// Without pairing the scanner opens; the tour is sent with the next tap. For a tour an
/// account synchronises it is the side path "Direkt an Base senden", only with a pairing.
struct SendTourButton: View {
    @ObservedObject var transfer: TransferController
    let track: TrackSummary
    /// The tour cannot be sent yet (its points are still at the server).
    var blocked = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if transfer.sendingTrack == track.id {
                SendProgressView(transfer: transfer)
            } else if SendRule.sendsFromTour(sync: track.sync, paired: transfer.base != nil) {
                Button {
                    transfer.sendTapped(track)
                } label: {
                    Text(SendRule.title(sync: track.sync))
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, minHeight: 56)
                }
                .buttonStyle(ZGButtonStyle(SendRule.isMainAction(sync: track.sync) ? .primary : .neutral))
                // Once paired the row of the list gave it 44 pt and the button gave way; it keeps its 56.
                .fixedSize(horizontal: false, vertical: true)
                .disabled(transfer.sendLocked || blocked)
                .accessibilityIdentifier("tour-send")
            }
            TransferStatusLabel(transfer: transfer, trackId: track.id, sync: track.sync, detail: true)
            TransferMessageLine(transfer: transfer)
        }
    }
}

/// "An Base senden" the same way in the tour and in its row of the list.
extension TransferController {
    /// A send or a pairing runs: "An Base senden" waits.
    var sendLocked: Bool { sending || pairing }

    /// Sends `track`; without a pairing the way leads to "Verbindungen" (`wantsPairing`).
    func sendTapped(_ track: TrackSummary) {
        Task { await send(track) }
    }
}

/// Why the last send failed, until it is tapped away; not while sending.
struct TransferMessageLine: View {
    @ObservedObject var transfer: TransferController

    var body: some View {
        if let message = transfer.message, !transfer.sending {
            Text(message)
                .font(.callout)
                .foregroundStyle(.red)
                .accessibilityIdentifier("transfer-message")
                .onTapGesture { transfer.message = nil }
        }
    }
}

/// "Neue an Base senden (n)" above the tracks, only with pairing and something to send;
/// while sending, its progress; afterwards, what came of it. Tours an account
/// synchronises do not count: with an account the button is usually gone.
struct SendNewToursButton: View {
    @ObservedObject var transfer: TransferController
    let tracks: [TrackSummary]

    var body: some View {
        if transfer.base != nil {
            let batch = tracks.filter {
                SendRule.counts(inBatch: transfer.states[$0.id]?.inBatch == true, sync: $0.sync)
            }
            if transfer.sendingBatch {
                SendProgressView(transfer: transfer)
            } else if !batch.isEmpty {
                Button {
                    Task { await transfer.sendNew(batch) }
                } label: {
                    Text("Neue an Base senden (\(batch.count))")
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, minHeight: 44)
                }
                // Neutral: an open row of the list holds the main action ("Ansehen").
                .buttonStyle(ZGButtonStyle())
                .disabled(transfer.sending || transfer.pairing)
                .accessibilityIdentifier("tours-send-new")
            }
            if let summary = transfer.summaryText, !transfer.sending {
                Text(summary)
                    .font(.callout)
                    .accessibilityIdentifier("send-summary")
                    .onTapGesture { transfer.summaryText = nil }
            }
        }
    }
}
