import SwiftUI

/// The entry "Konto" under the server's address in "Regionen". Greyed out
/// until an address is entered, unless an account is already on the iPhone.
struct AccountEntry: View {
    @ObservedObject var account: AccountController
    /// The field "Server" holds an address.
    let hasServer: Bool

    var body: some View {
        let state = account.status?.state ?? "no_account"
        let usable = hasServer || state != "no_account"
        NavigationLink {
            AccountView(account: account)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text("Konto")
                if !usable {
                    Text("Zuerst die Adresse des Servers eintragen")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } else if state == "signed_in" {
                    Text("Angemeldet als \(account.accountName)")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } else if state == "disconnected" {
                    Text("Nicht mehr mit dem Server verbunden")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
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
    @State private var confirmSignOut = false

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
            account.scanned(text)
        }) {
            ScanSheet(
                title: "Code scannen",
                hint: "Halte die Kamera auf den QR-Code der Einladung oder von „Gerät hinzufügen“ in Base.",
                foreignHint: AccountTexts.notAnAccountCode,
                typeInstead: "Eine Einladung lässt sich stattdessen über „Einladungscode eingeben“ eintippen.",
                forAccounts: true,
                accept: { [account] text in account.isAccountCode(text) ? text : nil },
                found: { text in scannedText = text })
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
            Text("Die Adresse wird unter „Server“ eingetragen.")
        }
        .confirmationDialog(
            "Abmelden? Deine Touren bleiben auf diesem iPhone.", isPresented: $confirmSignOut,
            titleVisibility: .visible
        ) {
            Button("Abmelden", role: .destructive) { account.signOut() }
            Button("Abbrechen", role: .cancel) {}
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
                if account.working {
                    ProgressView()
                } else {
                    Button("Abmelden", role: .destructive) { confirmSignOut = true }
                        .accessibilityIdentifier("account-sign-out")
                }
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
