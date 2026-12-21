// Throwaway spike: voice call between two test apps over WebRTC, relay only through coturn.
import SwiftUI
import AVFoundation

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        // PushKit must be registered at every launch, also when iOS starts the app for a VoIP push.
        Telefon.shared.setUp()
        Model.shared.launched()
        return true
    }
}

@main
struct AnrufVersuchApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) var delegate

    var body: some Scene {
        WindowGroup { ContentView(model: Model.shared) }
    }
}

struct ContentView: View {
    @ObservedObject var model: Model

    var body: some View {
        NavigationStack {
            Form {
                Section("Einstellungen") {
                    TextField("Adresse, z. B. 192.168.2.45:8771", text: $model.address)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .keyboardType(.URL)
                    TextField("Mein Name (iphone / sim)", text: $model.me)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                    TextField("Gegenseite (sim / iphone)", text: $model.peer)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button("Speichern und verbinden") { model.saveAndConnect() }
                    Button("Server-Ping messen") { model.measurePing() }
                }
                Section("Zustand") {
                    Text("Server: \(model.signalState)")
                    Text("Anruf: \(model.callState)")
                    if let from = model.incomingFrom {
                        Text("Eingehender Anruf von \(from)").bold()
                        HStack {
                            Button("Annehmen") { model.answer() }.buttonStyle(.borderedProminent)
                            Button("Ablehnen", role: .destructive) { model.hangup() }.buttonStyle(.bordered)
                        }
                    }
                    if model.inCall {
                        Button("Auflegen", role: .destructive) { model.hangupTapped() }
                        Toggle("Stumm", isOn: Binding(get: { model.muted }, set: { model.setMuted($0) }))
                        Toggle("Lautsprecher", isOn: Binding(get: { model.speaker }, set: { model.setSpeaker($0) }))
                        Button("ICE neu starten") { model.requestIceRestart(reason: "von Hand") }
                    } else if model.incomingFrom == nil {
                        Button("Anrufen") { model.callTapped() }.disabled(model.peer.isEmpty)
                    }
                }
                if !model.stats.isEmpty {
                    Section("Verbindung") {
                        Text(model.stats).font(.system(.footnote, design: .monospaced))
                    }
                }
                Section("VoIP-Kennzeichen") {
                    Text(model.voipToken.isEmpty ? "(keins – im Simulator normal)" : model.voipToken)
                        .font(.system(.caption2, design: .monospaced)).textSelection(.enabled)
                    if !model.voipToken.isEmpty {
                        Button("Kopieren") { UIPasteboard.general.string = model.voipToken }
                        ShareLink("Teilen", item: model.voipToken)
                    }
                }
                Section("Protokoll") {
                    ShareLink("Protokoll teilen", item: model.lines.reversed().joined(separator: "\n"))
                    Button("Leeren") { model.lines.removeAll() }
                    ForEach(Array(model.lines.prefix(200).enumerated()), id: \.offset) { _, line in
                        Text(line).font(.system(.caption2, design: .monospaced))
                    }
                }
            }
            .navigationTitle("Anruf-Versuch")
        }
    }
}
