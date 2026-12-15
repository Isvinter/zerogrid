import SwiftUI
import UIKit
import UserNotifications

@main
struct WeckrufVersuchApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup { ContentView(model: .shared) }
    }
}

@MainActor
final class Model: ObservableObject {
    static let shared = Model()
    @Published var token = ""
    @Published var pushError = ""
}

final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { granted, _ in
            DispatchQueue.main.async {
                if !granted { Model.shared.pushError = "Mitteilungen sind nicht erlaubt." }
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        Model.shared.token = token.map { String(format: "%02x", $0) }.joined()
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        Model.shared.pushError = error.localizedDescription
    }

    // Shown in front as well.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .list, .sound])
    }
}

struct ContentView: View {
    @ObservedObject var model: Model
    @State private var address = AddressStore.load().address ?? ""
    @State private var saved = ""
    @State private var result = ""
    @State private var running = false

    var body: some View {
        Form {
            Section("1. Server") {
                TextField("192.0.2.45:8770", text: $address)
                    .keyboardType(.numbersAndPunctuation)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                Button("Speichern") {
                    let status = AddressStore.save(address.trimmingCharacters(in: .whitespaces))
                    saved = status == errSecSuccess ? "Gespeichert" : "Fehler \(status)"
                }
                if !saved.isEmpty { Text(saved) }
            }
            Section("2. Aus der App prüfen") {
                Button(running ? "Prüft …" : "Jetzt prüfen") {
                    running = true
                    Task {
                        result = await Probe().run(limit: 24)
                        running = false
                    }
                }
                .disabled(running)
                if !result.isEmpty { Text(result) }
            }
            Section("3. Geräte-Kennzeichen") {
                if !model.pushError.isEmpty { Text(model.pushError).foregroundStyle(.red) }
                Text(model.token.isEmpty ? "Wartet auf Apple …" : model.token)
                    .font(.footnote.monospaced())
                    .textSelection(.enabled)
                Button("Kopieren") { UIPasteboard.general.string = model.token }
                    .disabled(model.token.isEmpty)
            }
        }
    }
}
