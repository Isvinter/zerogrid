import SwiftUI

/// The row "Zusatzgewicht [ ] kg" with what it is meant for, and the text of an
/// error below it. The decimal keyboard has no return key: while the field is
/// typed into, "Fertig" beside it closes the keyboard, so that it never stays
/// over a button below.
struct LoadField: View {
    @Binding var text: String
    /// Below the field; the range or what to type, never the input.
    let error: String?
    /// The identifier of the field; the error is `<id>-error`, "Fertig" `<id>-done`.
    let id: String
    /// Below "Zusatzgewicht": what it is meant for.
    let hint: String
    /// Told when the field gets the keyboard (true) and when it loses it (false), "Fertig" included.
    let onTyping: ((Bool) -> Void)?
    @FocusState private var typing: Bool

    init(
        text: Binding<String>, error: String?, id: String, hint: String = "Rucksack, Taschen, Einkauf",
        onTyping: ((Bool) -> Void)? = nil
    ) {
        _text = text
        self.error = error
        self.id = id
        self.hint = hint
        self.onTyping = onTyping
    }

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s1) {
            HStack(spacing: ZG.Space.s2) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Zusatzgewicht")
                        .foregroundStyle(ZG.Color.text)
                    Text(hint)
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                }
                Spacer(minLength: ZG.Space.s2)
                TextField("", text: $text)
                    .keyboardType(.decimalPad)
                    .multilineTextAlignment(.trailing)
                    .monospacedDigit()
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 72)
                    .focused($typing)
                    .onChange(of: typing) { on in onTyping?(on) }
                    .accessibilityLabel("Zusatzgewicht")
                    .accessibilityIdentifier(id)
                Text("kg")
                    .foregroundStyle(ZG.Color.muted)
                if typing {
                    Button("Fertig") { typing = false }
                        .buttonStyle(ZGButtonStyle(compact: true))
                        .accessibilityIdentifier("\(id)-done")
                }
            }
            if let error {
                Text(error)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("\(id)-error")
            }
        }
    }
}
