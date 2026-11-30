import SwiftUI

/// Under the address of Base in "Regionen": pair with Base to send tours, or
/// end the pairing. Base shows the code under Karten → Im Heimnetz freigeben → „Gerät koppeln“.
struct PairingSection: View {
    @ObservedObject var transfer: TransferController
    @State private var scanning = false
    @State private var confirmUnpair = false

    var body: some View {
        Section("Touren an Base senden") {
            VStack(alignment: .leading, spacing: 8) {
                if let base = transfer.base {
                    Label("Mit Base gekoppelt", systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                        .accessibilityIdentifier("pair-status")
                    Text(base.address)
                        .font(.footnote.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                    Button("Kopplung aufheben", role: .destructive) { confirmUnpair = true }
                        .buttonStyle(.bordered)
                        .disabled(transfer.sending)
                        .accessibilityIdentifier("pair-remove")
                } else {
                    Text("Koppeln, um Touren an Base zu senden. Den Code zeigt Base unter Karten → "
                        + "Im Heimnetz freigeben → „Gerät koppeln“.")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    HStack {
                        Button("Mit Base koppeln") { scanning = true }
                            .buttonStyle(.borderedProminent)
                            .disabled(transfer.pairing)
                            .accessibilityIdentifier("pair-scan")
                        if transfer.pairing {
                            ProgressView()
                        }
                    }
                }
                if let message = transfer.message {
                    Text(message)
                        .font(.callout)
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("transfer-message")
                        .onTapGesture { transfer.message = nil }
                }
            }
        }
        .sheet(isPresented: $scanning) {
            PairScanSheet(transfer: transfer)
        }
        .confirmationDialog(
            "Kopplung mit Base aufheben?", isPresented: $confirmUnpair, titleVisibility: .visible
        ) {
            Button("Kopplung aufheben", role: .destructive) { transfer.unpair() }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Halb gesendete Touren werden verworfen. Zum Senden muss Trail neu gekoppelt werden.")
        }
    }
}

/// The scanner for the pairing code of Base; it pairs as soon as it found one.
struct PairScanSheet: View {
    @ObservedObject var transfer: TransferController

    var body: some View {
        ScanSheet(
            title: "Mit Base koppeln", hint: "Halte die Kamera auf den Kopplungscode in Base.",
            foreignHint: "Das ist kein Kopplungscode. Er steht in Base unter Karten → Im Heimnetz freigeben → "
                + "„Gerät koppeln“.",
            // The code holds a key: it cannot be typed.
            typeInstead: nil,
            accept: { [transfer] text in transfer.isPairCode(text) ? text : nil },
            found: { [transfer] code in Task { await transfer.pair(code) } })
    }
}
