import SwiftUI

/// The shared building blocks of the settings, drawn with the tokens of
/// `ZG` only. Dark follows `panelBackground`: black with a thin border.

/// A row of the settings: a symbol, a title and what stands there now. The
/// "›" comes from the list, which draws it for every link.
struct SettingsRow: View {
    let symbol: String
    let title: String
    /// What stands there now; empty for nothing.
    let value: String

    var body: some View {
        HStack(spacing: ZG.Space.s3) {
            Image(systemName: symbol)
                .font(.body)
                .foregroundStyle(ZG.Color.accent)
                .frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .foregroundStyle(ZG.Color.text)
                if !value.isEmpty {
                    Text(value)
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                }
            }
            Spacer(minLength: ZG.Space.s2)
        }
        .padding(.vertical, ZG.Space.s1)
        .contentShape(Rectangle())
    }
}

/// One connection under "Verbindungen": what it is for, how it stands, and
/// what can be done with it.
struct ConnectionCard<Actions: View>: View {
    let title: String
    let text: String
    let state: ConnectionState
    /// The identifier of the line with the state, for the tests.
    let stateIdentifier: String
    @ViewBuilder let actions: () -> Actions

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            Text(title)
                .font(.headline)
                .foregroundStyle(ZG.Color.text)
            Text(text)
                .font(.callout)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
            Text(state.text)
                .font(.callout.weight(.semibold))
                .foregroundStyle(stateColor)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier(stateIdentifier)
            actions()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(ZG.Space.s4)
        .panelBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.group))
    }

    private var stateColor: Color {
        switch state {
        case .connected, .mapsOnly: return ZG.Color.accent
        case .none, .unreachable: return ZG.Color.muted
        }
    }
}
