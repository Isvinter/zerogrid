import SwiftUI
import UIKit

/// The row "Körperdaten" in the settings, below "Konto": on a device that never had an account the body
/// data count without one too. Its value is `BodyController.rowText`.
struct BodyRow: View {
    @ObservedObject var controller: BodyController

    var body: some View {
        NavigationLink(value: SettingsPage.body) {
            SettingsRow(symbol: "figure.walk", title: "Körperdaten", value: controller.rowText, valueLines: 2)
        }
        .accessibilityIdentifier("settings-body")
    }
}

/// The page "Körperdaten": sex, year of birth, height, weight and bike weight,
/// only for the energy of the tours; below them the state of the copy on the
/// server and, where the key is missing, the password of the account. The
/// password is taken out of its field with every try.
struct BodyPage: View {
    @ObservedObject private var controller: BodyController
    /// "Passwort eingeben" was tapped.
    @State private var typingPassword = false
    @State private var password = ""
    @FocusState private var focus: Field?

    private enum Field: Hashable {
        case birthYear, height, weight, bike, password
    }

    init(body: BodyController) {
        _controller = ObservedObject(wrappedValue: body)
    }

    var body: some View {
        List {
            if controller.signedOut {
                // Signed out: nothing of an account shows, only why.
                Section {
                    Text(controller.message ?? "")
                        .foregroundStyle(ZG.Color.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("body-error")
                }
            } else {
                form
            }
        }
        .listStyle(.plain)
        // Scrolling lets the keyboard go: "Speichern" comes into reach.
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Körperdaten")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            // The number keyboards have no return key.
            ToolbarItemGroup(placement: .keyboard) {
                Spacer()
                Button("Fertig") { focus = nil }
                    .accessibilityIdentifier("body-keyboard-done")
            }
        }
        .onAppear { controller.appeared() }
        // Opened with the password (or the state changed elsewhere): the field goes, empty.
        .onChange(of: controller.sync?.asksPassword ?? false) { asks in
            if !asks { closePassword() }
        }
        // The unsaved draft goes only when the page leaves the path (`SheetModel.onBodyPageLeft`), not when
        // the sheet is lowered or another tab shows.
        .onDisappear { closePassword() }
    }

    /// The fields, "Speichern" and the state of the copy on the server.
    @ViewBuilder private var form: some View {
        Section {
            Text("nur für die Energieberechnung")
                .font(.footnote)
                .foregroundStyle(ZG.Color.muted)
            Picker("Geschlecht", selection: $controller.sex) {
                Text("weiblich").tag("female")
                Text("männlich").tag("male")
                Text("keine Angabe").tag("unspecified")
                // A value of a newer version stays as it is.
                if !["female", "male", "unspecified"].contains(controller.sex) {
                    Text(controller.sex).tag(controller.sex)
                }
            }
            .pickerStyle(.menu)
            .accessibilityIdentifier("body-sex")
            number("Geburtsjahr", text: $controller.birthYear, unit: nil, keyboard: .numberPad, field: .birthYear,
                   id: "body-birth-year")
            fieldError(BodyController.birthYearField, id: "body-error-birth-year")
            number("Größe", text: $controller.height, unit: "cm", keyboard: .numberPad, field: .height,
                   id: "body-height")
            fieldError(BodyController.heightField, id: "body-error-height")
            number("Gewicht", text: $controller.weight, unit: "kg", keyboard: .decimalPad, field: .weight,
                   id: "body-weight")
            fieldError(BodyController.weightField, id: "body-error-weight")
            number("Radgewicht", text: $controller.bike, unit: "kg", keyboard: .decimalPad, field: .bike,
                   id: "body-bike")
            fieldError(BodyController.bikeField, id: "body-error-bike")
            if let message = controller.message {
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("body-error")
            }
        }
        Section {
            HStack(spacing: ZG.Space.s3) {
                Button("Speichern") {
                    focus = nil
                    controller.save()
                }
                .buttonStyle(ZGButtonStyle(.primary))
                .disabled(controller.working)
                .accessibilityIdentifier("body-save")
                if controller.working {
                    ProgressView()
                } else if controller.saved {
                    Text("Gespeichert")
                        .foregroundStyle(ZG.Color.accent)
                        .accessibilityIdentifier("body-saved")
                }
            }
        }
        if let sync = controller.sync {
            Section {
                Text(sync.text)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("body-sync")
                if sync.asksPassword {
                    if typingPassword {
                        passwordBox
                    } else {
                        Button("Passwort eingeben") {
                            controller.dropPasswordError()
                            typingPassword = true
                            focus = .password
                        }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("body-password-open")
                    }
                }
            }
        }
    }

    /// "Passwort des Kontos" with "Übernehmen" and "Abbrechen"; the error of the last try below.
    @ViewBuilder private var passwordBox: some View {
        SecureField("Passwort des Kontos", text: $password)
            .textContentType(.password)
            .focused($focus, equals: .password)
            .submitLabel(.done)
            .onSubmit { submitPassword() }
            .accessibilityIdentifier("body-password")
        if let error = controller.passwordError {
            Text(error)
                .font(.footnote)
                .foregroundStyle(ZG.Color.danger)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("body-password-error")
        }
        HStack(spacing: ZG.Space.s3) {
            Button("Übernehmen") { submitPassword() }
                .buttonStyle(ZGButtonStyle(.primary))
                .disabled(password.isEmpty || controller.working)
                .accessibilityIdentifier("body-password-submit")
            Button("Abbrechen") { closePassword() }
                .buttonStyle(ZGButtonStyle())
                .accessibilityIdentifier("body-password-cancel")
        }
    }

    /// A number field with its label and unit, as in the gear form.
    private func number(
        _ label: String, text: Binding<String>, unit: String?, keyboard: UIKeyboardType, field: Field, id: String
    ) -> some View {
        HStack(spacing: ZG.Space.s2) {
            Text(label)
            TextField("", text: text)
                .keyboardType(keyboard)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .focused($focus, equals: field)
                .accessibilityLabel(label)
                .accessibilityIdentifier(id)
            if let unit {
                Text(unit)
                    .foregroundStyle(ZG.Color.muted)
            }
        }
    }

    /// The text of the field's error, below the field; the input stays as typed.
    @ViewBuilder private func fieldError(_ field: String, id: String) -> some View {
        if let error = controller.fieldError, error.field == field {
            Text(error.text)
                .font(.footnote)
                .foregroundStyle(ZG.Color.danger)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier(id)
        }
    }

    /// The typed password goes to the controller, and the field is empty again: it is kept no longer than
    /// one try.
    private func submitPassword() {
        // While a call runs nothing is sent: the field keeps what was typed.
        guard !controller.working, !password.isEmpty else { return }
        let typed = password
        password = ""
        controller.givePassword(typed)
    }

    private func closePassword() {
        typingPassword = false
        password = ""
        controller.dropPasswordError()
        if focus == .password { focus = nil }
    }
}
