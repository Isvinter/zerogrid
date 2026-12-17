import SwiftUI
import UIKit

private struct WakeKey: EnvironmentKey {
    static let defaultValue: WakeController? = nil
}

extension EnvironmentValues {
    /// Registers for wake-ups; nil where there is nothing to register (`-messageFakes`).
    var wake: WakeController? {
        get { self[WakeKey.self] }
        set { self[WakeKey.self] = newValue }
    }
}

/// The row "Konto" on top of the settings. Greyed out until the server has an
/// address, unless an account is already on the iPhone.
struct AccountEntry: View {
    @ObservedObject var account: AccountController
    /// "Verbindungen" holds an address of the server.
    let hasServer: Bool

    var body: some View {
        let state = account.status?.state ?? "no_account"
        let usable = hasServer || state != "no_account"
        let value: String
        if !usable {
            value = "Zuerst unter Verbindungen den Server eintragen"
        } else if state == "signed_in" {
            value = "Angemeldet als \(account.accountName)"
        } else if state == "disconnected" {
            value = "Nicht mehr mit dem Server verbunden"
        } else {
            value = "Nicht angemeldet"
        }
        return NavigationLink(value: SettingsPage.account) {
            SettingsRow(symbol: "person.crop.circle", title: "Konto", value: value)
        }
        .disabled(!usable)
        .accessibilityIdentifier("account-entry")
    }
}

/// The page "Konto": sign in (password, scanned code or invitation), who is
/// signed in, sign out. A phone has one account: once one is here, only it
/// can sign in again.
struct AccountView: View {
    @ObservedObject var account: AccountController
    @Environment(\.wake) private var wake
    /// The scanner of the settings; it takes the codes of Base too and sends
    /// them to "Verbindungen". Nil: only codes of accounts, used here.
    var scanner: CodeScanner?
    @State private var login = ""
    @State private var password = ""
    @State private var inviteCode = ""
    @State private var invitePassword = ""
    @State private var inviteRepeat = ""
    /// "Einladungscode eingeben" was tapped, or an invitation was scanned.
    @State private var typingInvite = false
    @State private var scanning = false
    /// The code the scanner found, used once the scanner is gone: a question
    /// it raises cannot be shown while the scanner is still closing.
    @State private var scannedText: String?

    var body: some View {
        List {
            if let error = account.error {
                Text(error)
                    .font(.callout)
                    .foregroundStyle(.red)
                    .accessibilityIdentifier("account-error")
                    .onTapGesture { account.error = nil }
            }
            switch account.status?.state ?? "no_account" {
            case "signed_in":
                signedIn
            case "disconnected":
                disconnected
                codes
            default:
                signIn
                codes
            }
        }
        .navigationTitle("Konto")
        .navigationBarTitleDisplayMode(.inline)
        .disabled(account.working)
        .onAppear { account.check() }
        // A second question left over from an earlier visit is not asked later.
        .onDisappear { account.dropRemovalQuestion() }
        // A scanned invitation: the code is there, the new password is missing.
        .onChange(of: account.scannedInvite) { code in
            guard let code else { return }
            inviteCode = code
            typingInvite = true
            account.scannedInvite = nil
        }
        .sheet(isPresented: $scanning, onDismiss: {
            guard let text = scannedText else { return }
            scannedText = nil
            if let scanner { scanner.found(text) } else { account.scanned(text) }
        }) {
            ScanSheet(
                title: "Code scannen",
                hint: "Halte die Kamera auf den QR-Code der Einladung oder von „Gerät hinzufügen“ in Base.",
                foreignHint: AccountTexts.notAnAccountCode,
                typeInstead: "Eine Einladung lässt sich stattdessen über „Einladungscode eingeben“ eintippen.",
                forAccounts: true,
                accept: { [account, scanner] text in
                    if let scanner { return scanner.accept(text) }
                    return account.isAccountCode(text) ? text : nil
                },
                found: { text in scannedText = text })
                .openPage(.input)
        }
        .alert(
            "Konto übernehmen?",
            isPresented: Binding(get: { account.claim != nil }, set: { if !$0 { account.claim = nil } }),
            presenting: account.claim
        ) { question in
            Button("Übernehmen") { account.answerClaim(question, yes: true) }
            Button("Abbrechen", role: .cancel) { account.answerClaim(question, yes: false) }
        } message: { question in
            Text(question.text)
        }
        .alert(
            Text("Server \(account.serverQuestion?.server ?? "") verwenden?"),
            isPresented: Binding(
                get: { account.serverQuestion != nil }, set: { if !$0 { account.serverQuestion = nil } }),
            presenting: account.serverQuestion
        ) { question in
            Button("Verwenden") { account.useScannedServer(question) }
            Button("Abbrechen", role: .cancel) { account.serverQuestion = nil }
        } message: { _ in
            Text("Die Adresse wird unter „Verbindungen“ als Server eingetragen.")
        }
        .confirmationDialog(
            "Sollen deine Touren auf diesem iPhone bleiben?",
            isPresented: Binding(
                get: { account.signOutQuestion != nil }, set: { if !$0 { account.signOutQuestion = nil } }),
            titleVisibility: .visible,
            presenting: account.signOutQuestion
        ) { question in
            Button("Behalten") { account.answerSignOut(question, keep: true) }
                .accessibilityIdentifier("account-sign-out-keep")
            Button("Vom iPhone löschen", role: .destructive) { account.answerSignOut(question, keep: false) }
                .accessibilityIdentifier("account-sign-out-delete")
            Button("Abbrechen", role: .cancel) { account.signOutQuestion = nil }
        } message: { question in
            // What is not at the server yet stands before "Vom iPhone löschen"; empty if nothing.
            Text(question.warning)
        }
        .alert(
            "Wirklich vom iPhone löschen?",
            isPresented: Binding(
                get: { account.removalQuestion != nil }, set: { if !$0 { account.removalQuestion = nil } }),
            presenting: account.removalQuestion
        ) { question in
            Button("Vom iPhone löschen", role: .destructive) { account.answerRemoval(question, yes: true) }
                .accessibilityIdentifier("account-remove-confirm")
            Button("Abbrechen", role: .cancel) { account.answerRemoval(question, yes: false) }
        } message: { question in
            Text(question.warning)
        }
    }

    // MARK: Without an account

    @ViewBuilder private var signIn: some View {
        Section("Anmelden") {
            TextField("Anmeldename", text: $login)
                .textContentType(.username)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .accessibilityIdentifier("account-login")
            SecureField("Passwort", text: $password)
                .textContentType(.password)
                .accessibilityIdentifier("account-password")
            submit("Anmelden", id: "account-sign-in", ready: !login.isEmpty && !password.isEmpty) {
                account.signIn(login: login, password: takePassword())
            }
        }
    }

    @ViewBuilder private var codes: some View {
        Section {
            Button("Code scannen") { scanning = true }
                .accessibilityIdentifier("account-scan")
            if !typingInvite {
                Button("Einladungscode eingeben") { typingInvite = true }
                    .accessibilityIdentifier("account-invite")
            }
        }
        if typingInvite {
            Section("Einladung") {
                TextField("Code", text: $inviteCode)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("account-invite-code")
                SecureField("Passwort", text: $invitePassword)
                    .textContentType(.newPassword)
                    .accessibilityIdentifier("account-invite-password")
                SecureField("Passwort wiederholen", text: $inviteRepeat)
                    .textContentType(.newPassword)
                    .accessibilityIdentifier("account-invite-repeat")
                submit(
                    "Einlösen", id: "account-invite-submit",
                    ready: !inviteCode.isEmpty && !invitePassword.isEmpty && !inviteRepeat.isEmpty
                ) {
                    let (chosen, repeated) = (invitePassword, inviteRepeat)
                    invitePassword = ""
                    inviteRepeat = ""
                    account.redeemInvite(code: inviteCode, password: chosen, repeated: repeated)
                }
            }
        }
    }

    // MARK: With an account

    @ViewBuilder private var signedIn: some View {
        if let status = account.status {
            Section {
                Text("Angemeldet als \(account.accountName)")
                    .accessibilityIdentifier("account-signed-in")
                Text(status.server)
                    .font(.callout.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .accessibilityIdentifier("account-server")
            }
            SyncSection(sync: account.sync)
            FullPicturesSection(sync: account.sync)
            if let wake { WakeSection(wake: wake) }
            signOutSection
        }
    }

    /// "Abmelden", with the question whether the tours stay on this iPhone.
    @ViewBuilder private var signOutSection: some View {
        Section {
            if account.working {
                ProgressView()
            } else {
                Button("Abmelden", role: .destructive) { account.askSignOut() }
                    .accessibilityIdentifier("account-sign-out")
            }
        }
    }

    /// The access is gone, the entries are here: only the same account signs in
    /// again, with its password or a code (the codes follow below).
    @ViewBuilder private var disconnected: some View {
        if let status = account.status {
            Section {
                Text("Nicht mehr mit dem Server verbunden")
                    .accessibilityIdentifier("account-disconnected")
                Text(status.server)
                    .font(.callout.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                // A phone has one account: a code of another one is refused by the server.
                Text("Auf diesem iPhone liegen Touren des Kontos ‚\(account.accountName)‘. "
                    + "Hier lässt sich nur dieses Konto wieder anmelden.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("account-only-this")
            }
            Section("Neu anmelden") {
                LabeledContent("Anmeldename", value: status.login)
                    .accessibilityIdentifier("account-login-fixed")
                SecureField("Passwort", text: $password)
                    .textContentType(.password)
                    .accessibilityIdentifier("account-password")
                submit("Neu anmelden", id: "account-sign-in-again", ready: !password.isEmpty) {
                    account.signIn(login: status.login, password: takePassword())
                }
            }
            // The way to another account: sign out and delete the tours from the iPhone.
            signOutSection
        }
    }

    // MARK: Parts

    /// A button that sends what was typed; while a call runs, the progress in its place.
    @ViewBuilder
    private func submit(_ title: String, id: String, ready: Bool, action: @escaping () -> Void) -> some View {
        if account.working {
            HStack(spacing: 8) {
                ProgressView()
                Text("Einen Moment …")
                    .foregroundStyle(.secondary)
            }
        } else {
            Button(title, action: action)
                .disabled(!ready)
                .accessibilityIdentifier(id)
        }
    }

    /// The typed password, and the field empty again: it is kept no longer than one attempt.
    private func takePassword() -> String {
        let typed = password
        password = ""
        return typed
    }
}

/// The synchronisation on the page "Konto": its status, what is still to be
/// done, "Jetzt abgleichen" and the switch for mobile data. Only with an account.
private struct SyncSection: View {
    @ObservedObject var sync: SyncController

    var body: some View {
        Section {
            if let status = sync.status {
                // "vor 1 Minute" becomes "vor 2 Minuten" without anything happening.
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    Text(SyncTexts.status(status, now: context.date))
                        .foregroundStyle(SyncTexts.isProblem(status) ? Color.orange : Color.primary)
                        .accessibilityIdentifier("sync-status")
                }
                let backlog = SyncTexts.backlog(status)
                if !backlog.isEmpty {
                    Text(backlog)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("sync-backlog")
                }
                let held = SyncTexts.heldBack(status.heldBack)
                if !held.isEmpty {
                    Text(held)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("sync-held-back")
                }
                Button(SyncTexts.now) { sync.syncNow() }
                    .disabled(status.phase == "running")
                    .accessibilityIdentifier("sync-now")
            }
            Toggle(SyncTexts.mobileData, isOn: Binding(get: { sync.mobileData }, set: { sync.setMobileData($0) }))
                .accessibilityIdentifier("sync-mobile-data")
            if let error = sync.error {
                Text(error)
                    .font(.callout)
                    .foregroundStyle(.red)
                    .onTapGesture { sync.error = nil }
            }
        }
        .onAppear { sync.refresh() }
    }
}

/// "Bilder in voller Auflösung senden", for the messages sent from this iPhone.
private struct FullPicturesSection: View {
    @ObservedObject var sync: SyncController

    var body: some View {
        Section {
            Toggle(
                MessageTexts.fullPictures,
                isOn: Binding(get: { sync.fullPictures }, set: { sync.setFullPictures($0) })
            )
            .accessibilityIdentifier("messages-full-pictures")
        } footer: {
            Text(MessageTexts.fullPicturesHint)
        }
        .onAppear { sync.readFullPictures() }
    }
}

/// "Mitteilungen bei neuen Nachrichten", for this iPhone; only if the account's
/// server wakes this app. Turned off in the settings of the iPhone, the way there instead.
private struct WakeSection: View {
    @ObservedObject var wake: WakeController

    var body: some View {
        switch wake.row {
        case .hidden:
            EmptyView()
        case .on, .off:
            Section {
                Toggle(WakeTexts.toggle, isOn: Binding(get: { wake.row == .on }, set: { wake.setWanted($0) }))
                    .accessibilityIdentifier("wake-switch")
            } footer: {
                Text(WakeTexts.hint)
            }
        case .denied:
            Section {
                VStack(alignment: .leading, spacing: 2) {
                    Text(WakeTexts.toggle)
                    Text(WakeTexts.denied)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("wake-denied")
                Button(WakeTexts.openSettings) {
                    if let url = URL(string: UIApplication.openNotificationSettingsURLString) {
                        UIApplication.shared.open(url)
                    }
                }
                .accessibilityIdentifier("wake-settings")
            }
        }
    }
}
