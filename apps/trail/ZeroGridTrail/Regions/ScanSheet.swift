import AVFoundation
import SwiftUI
import VisionKit

/// The camera, looking for a QR code. `found` gets what `accept` makes of the
/// first code that is one; other codes are passed over. The scanner of the
/// settings takes every code of ZeroGrid. Where the camera cannot be used, it
/// says why.
struct ScanSheet: View {
    let title: String
    let hint: String
    let foreignHint: String
    /// Codes of accounts are this scanner's own, or `accept` sorts them out.
    let forAccounts: Bool
    /// The other way when the camera cannot be used; nil where there is none.
    let typeInstead: String?
    let accept: (String) -> String?
    let found: (String) -> Void

    /// Any code of ZeroGrid, as the settings scan it: `accept` says which.
    init(codes accept: @escaping (String) -> String?, found: @escaping (String) -> Void) {
        self.init(
            title: "QR-Code scannen", hint: "Halte die Kamera auf den QR-Code in Base.",
            foreignHint: "Das ist kein Code von ZeroGrid. Base zeigt ihn unter Einstellungen → Verbindungen → "
                + "„Gerät verbinden“.",
            typeInstead: "Die Adresse lässt sich stattdessen über „Adresse eingeben“ eintippen.",
            forAccounts: true, accept: accept, found: found)
    }

    init(
        title: String, hint: String, foreignHint: String, typeInstead: String?, forAccounts: Bool = false,
        accept: @escaping (String) -> String?, found: @escaping (String) -> Void
    ) {
        self.title = title
        self.hint = hint
        self.foreignHint = foreignHint
        self.forAccounts = forAccounts
        self.typeInstead = typeInstead
        self.accept = accept
        self.found = found
    }
    @Environment(\.dismiss) private var dismiss

    private enum Camera {
        case asking
        case ready
        case unavailable(String)
    }

    @State private var camera = Camera.asking
    /// Why the code seen last was not taken; nil before one was refused.
    @State private var refused: String?

    var body: some View {
        NavigationStack {
            Group {
                switch camera {
                case .asking:
                    ProgressView()
                case .ready:
                    QRScanner { text in
                        if let accepted = accept(text) {
                            found(accepted)
                            dismiss()
                        } else if !forAccounts && AccountLink.looksLikeOne(text) {
                            refused = AccountTexts.accountCodeElsewhere
                        } else {
                            refused = foreignHint
                        }
                    }
                    .ignoresSafeArea(edges: .bottom)
                    .overlay(alignment: .bottom) {
                        Text(refused ?? hint)
                            .font(.callout)
                            .padding(12)
                            .panelBackground(in: RoundedRectangle(cornerRadius: 12))
                            .padding()
                    }
                case .unavailable(let reason):
                    Text(reason)
                        .font(.callout)
                        .multilineTextAlignment(.center)
                        .padding()
                        .accessibilityIdentifier("scan-unavailable")
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen") { dismiss() }
                        .accessibilityIdentifier("scan-cancel")
                }
            }
        }
        .task { camera = await Self.check(typeInstead: typeInstead) }
    }

    /// Asks for the camera the first time and says whether the scanner can run.
    @MainActor
    private static func check(typeInstead: String?) async -> Camera {
        let instead = typeInstead.map { " \($0)" } ?? ""
        guard DataScannerViewController.isSupported else {
            return .unavailable("Dieses Gerät kann keine QR-Codes scannen.\(instead)")
        }
        var status = AVCaptureDevice.authorizationStatus(for: .video)
        if status == .notDetermined {
            status = await AVCaptureDevice.requestAccess(for: .video) ? .authorized : .denied
        }
        guard status == .authorized else {
            return .unavailable(
                "Kein Zugriff auf die Kamera – in den Einstellungen unter ZeroGrid Trail erlauben.\(instead)")
        }
        guard DataScannerViewController.isAvailable else {
            return .unavailable("Die Kamera ist gerade nicht verfügbar.\(instead)")
        }
        return .ready
    }
}

/// VisionKit's scanner, for QR codes only.
private struct QRScanner: UIViewControllerRepresentable {
    let scanned: (String) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(scanned: scanned)
    }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced,
            recognizesMultipleItems: false, isHighFrameRateTrackingEnabled: false, isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        try? scanner.startScanning()
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) {
        scanner.stopScanning()
    }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        private let scanned: (String) -> Void

        init(scanned: @escaping (String) -> Void) {
            self.scanned = scanned
        }

        func dataScanner(
            _ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]
        ) {
            for item in added {
                if case .barcode(let code) = item, let text = code.payloadStringValue {
                    scanned(text)
                }
            }
        }
    }
}
