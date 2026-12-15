import SwiftUI

/// The page "Verbindungen": the server for on the way, and Base at home.
/// One button scans the one code Base shows; it pairs and sets the address.
struct ConnectionsView: View {
    @ObservedObject var regions: RegionsController
    @ObservedObject var transfer: TransferController
    let scanner: CodeScanner
    @State private var scanning = false
    /// The code the scanner found, used once the scanner is gone: what it
    /// leads to cannot be shown while the scanner is still closing.
    @State private var scannedText: String?
    @State private var confirmUnpair = false
    @State private var typing = false
    @State private var address = ""
    @State private var typingServer = false
    @State private var serverAddress = ""

    var body: some View {
        ScrollView {
            VStack(spacing: ZG.Space.s4) {
                if let error = regions.error {
                    Text(error)
                        .font(.callout)
                        .foregroundStyle(ZG.Color.danger)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityIdentifier("connections-error")
                        .onTapGesture { regions.error = nil }
                }
                serverCard
                baseCard
            }
            .padding(ZG.Space.s4)
        }
        .background(ZG.Color.ground)
        .navigationTitle("Verbindungen")
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $scanning, onDismiss: {
            guard let text = scannedText else { return }
            scannedText = nil
            scanner.found(text)
        }) {
            ScanSheet(codes: scanner.accept) { scannedText = $0 }
                .openPage(.input)
        }
        .confirmationDialog(
            "Verbindung mit Base aufheben?", isPresented: $confirmUnpair, titleVisibility: .visible
        ) {
            Button("Verbindung aufheben", role: .destructive) { transfer.unpair() }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Halb gesendete Touren werden verworfen. Zum Senden muss der QR-Code in Base neu gescannt "
                + "werden. Karten und Routen bleiben.")
        }
        .alert("Adresse von Base", isPresented: $typing) {
            TextField("192.0.2.20:8765", text: $address)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Übernehmen") { regions.setSource(address) }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Nur für Karten und Routen. Sie steht in Base unter Einstellungen → Verbindungen.")
        }
        .alert("Adresse des Servers", isPresented: $typingServer) {
            TextField("10.8.0.1:8770", text: $serverAddress)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Übernehmen") { regions.setServerSource(serverAddress) }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Die Adresse des ZeroGrid-Servers, etwa im VPN. Leer lassen, um sie zu entfernen.")
        }
    }

    // MARK: The server

    private var serverCard: some View {
        ConnectionCard(
            title: "Server",
            text: "Für unterwegs: gleicht Touren mit deinem Konto ab und bietet Karten zum Laden an.",
            state: .server(source: regions.serverSource, error: regions.serverError),
            stateIdentifier: "server-state"
        ) {
            if !regions.serverSource.isEmpty {
                addressLine(regions.serverSource, identifier: "server-source")
            }
            Button(regions.serverSource.isEmpty ? "Adresse eingeben" : "Adresse ändern") {
                serverAddress = regions.serverSource
                typingServer = true
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("server-type")
        }
    }

    // MARK: Base at home

    private var baseCard: some View {
        ConnectionCard(
            title: "Base zu Hause",
            text: "Im selben WLAN: lädt Karten und Routen direkt vom Rechner und schickt Touren hin – ohne Server.",
            state: .base(
                source: regions.source, paired: transfer.base != nil, catalogError: regions.list?.catalogError),
            // The tests know a pairing by this line.
            stateIdentifier: transfer.base == nil ? "base-state" : "pair-status"
        ) {
            if !baseAddress.isEmpty {
                addressLine(baseAddress, identifier: "catalog-source")
            }
            HStack {
                Button("QR-Code in Base scannen") { scanning = true }
                    .buttonStyle(ZGButtonStyle(.primary))
                    .disabled(transfer.pairing || transfer.sending)
                    .accessibilityIdentifier("pair-scan")
                if transfer.pairing {
                    ProgressView()
                }
            }
            Text("In Base unter Einstellungen → Verbindungen „Gerät verbinden“ wählen.")
                .font(.footnote)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
            Button(regions.source.isEmpty ? "Adresse eingeben" : "Adresse ändern") {
                address = regions.source
                typing = true
            }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier("source-type")
            if transfer.base != nil {
                Button("Verbindung aufheben", role: .destructive) { confirmUnpair = true }
                    .buttonStyle(ZGButtonStyle(.danger))
                    .disabled(transfer.sending || transfer.pairing)
                    .accessibilityIdentifier("pair-remove")
            }
            if let message = transfer.message {
                Text(message)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("transfer-message")
                    .onTapGesture { transfer.message = nil }
            }
        }
    }

    /// The address of the maps; that of the pairing if there is no other.
    private var baseAddress: String {
        regions.source.isEmpty ? (transfer.base?.address ?? "") : regions.source
    }

    private func addressLine(_ address: String, identifier: String) -> some View {
        HStack {
            Text(address)
                .font(.callout.monospaced())
                .foregroundStyle(ZG.Color.text)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .accessibilityIdentifier(identifier)
            Spacer()
            if regions.reading { ProgressView() }
        }
    }
}
