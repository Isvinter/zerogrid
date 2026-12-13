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
    /// At most this many lines of `value`; nil for as many as it needs.
    var valueLines: Int?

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
                        .monospacedDigit()
                        .lineLimit(valueLines)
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

extension View {
    /// The fill and the thin edge of a tile in `shape`. With `fill` that colour is the fill
    /// (the accent of a chosen chip) and the edge goes. The edge is there for the dark look,
    /// where a tile is black on black.
    func tileBackground<S: InsettableShape>(in shape: S, fill: Color? = nil) -> some View {
        background(fill ?? ZG.Color.tile, in: shape)
            .overlay(shape.stroke(fill == nil ? ZG.Color.tileBorder : Color.clear, lineWidth: 1))
    }
}

/// A figure with its label above and its unit beside: one tile of the trip
/// figures.
struct Tile: View {
    let label: String
    let value: String
    let unit: String

    init(label: String, value: String, unit: String) {
        self.label = label
        self.value = value
        self.unit = unit
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label)
                .font(.system(size: ZG.FontSize.label))
                .foregroundStyle(ZG.Color.muted)
                .lineLimit(1)
            HStack(alignment: .firstTextBaseline, spacing: 3) {
                Text(value)
                    .font(.system(size: 22, weight: .semibold, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.text)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                if !unit.isEmpty {
                    Text(unit)
                        .font(.system(size: ZG.FontSize.label))
                        .foregroundStyle(ZG.Color.muted)
                        .lineLimit(1)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, ZG.Space.s3)
        .padding(.vertical, ZG.Space.s2)
        .tileBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.tile))
        .accessibilityElement(children: .combine)
    }
}

/// The look of every button of Trail: filled in the accent for the main action,
/// a tile with a thin edge for the others, the text in red for what deletes.
struct ZGButtonStyle: ButtonStyle {
    enum Kind { case primary, neutral, danger }

    let kind: Kind
    let compact: Bool

    init(_ kind: Kind = .neutral, compact: Bool = false) {
        self.kind = kind
        self.compact = compact
    }

    func makeBody(configuration: Configuration) -> some View {
        ZGButtonBody(kind: kind, compact: compact, configuration: configuration)
    }
}

/// The body of `ZGButtonStyle`: only a view reads `isEnabled` from the environment.
private struct ZGButtonBody: View {
    let kind: ZGButtonStyle.Kind
    let compact: Bool
    let configuration: ButtonStyle.Configuration
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: ZG.Radius.tile)
        configuration.label
            .font(.system(size: compact ? 13 : 15, weight: .semibold))
            .foregroundStyle(textColor)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .padding(.horizontal, compact ? ZG.Space.s3 : ZG.Space.s4)
            .frame(minHeight: compact ? 36 : 44)
            .tileBackground(in: shape, fill: kind == .primary ? ZG.Color.accent : nil)
            .overlay(shape.stroke(kind == .primary ? Color.clear : ZG.Color.line, lineWidth: 1))
            .contentShape(shape)
            .opacity(isEnabled ? (configuration.isPressed ? 0.8 : 1) : 0.4)
    }

    private var textColor: Color {
        switch kind {
        case .primary: return ZG.Color.onAccent
        case .neutral: return ZG.Color.text
        case .danger: return ZG.Color.danger
        }
    }
}

/// A row of segments of which one is chosen, like the switch of the map mode.
struct SegmentedBar<Value: Hashable>: View {
    let items: [(Value, String)]
    @Binding var selection: Value
    /// The accessibility identifier of the segment of a value.
    let identifier: (Value) -> String

    init(_ items: [(Value, String)], selection: Binding<Value>, identifier: @escaping (Value) -> String) {
        self.items = items
        self._selection = selection
        self.identifier = identifier
    }

    var body: some View {
        HStack(spacing: 2) {
            ForEach(Array(items.enumerated()), id: \.offset) { entry in
                let item = entry.element
                let chosen = item.0 == selection
                Button {
                    selection = item.0
                } label: {
                    Text(item.1)
                        .font(.system(size: 13, weight: chosen ? .semibold : .regular))
                        .foregroundStyle(chosen ? ZG.Color.accent : ZG.Color.muted)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                        .frame(maxWidth: .infinity, minHeight: 32)
                        .background(
                            chosen ? ZG.Color.selected : Color.clear, in: RoundedRectangle(cornerRadius: 8)
                        )
                        .contentShape(RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier(identifier(item.0))
                .accessibilityAddTraits(chosen ? .isSelected : [])
            }
        }
        .padding(2)
        .tileBackground(in: RoundedRectangle(cornerRadius: 10))
    }
}

/// A row of a list that opens in place: the whole head is one button; opened,
/// the row is tinted and the actions stand under it in one line, with `below` under them.
struct ExpandableRow<Label: View, Actions: View, Below: View>: View {
    let expanded: Bool
    let toggle: () -> Void
    let identifier: String
    let label: Label
    let actions: Actions
    let below: Below

    init(
        expanded: Bool, toggle: @escaping () -> Void, identifier: String,
        @ViewBuilder label: () -> Label, @ViewBuilder actions: () -> Actions, @ViewBuilder below: () -> Below
    ) {
        self.expanded = expanded
        self.toggle = toggle
        self.identifier = identifier
        self.label = label()
        self.actions = actions()
        self.below = below()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            Button(action: toggle) {
                label
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier(identifier)
            .accessibilityValue(expanded ? "aufgeklappt" : "")
            if expanded {
                HStack(spacing: 6) {
                    actions
                        .buttonStyle(ZGButtonStyle(compact: true))
                }
                below
            }
        }
        .padding(expanded ? ZG.Space.s2 : 0)
        .background(
            expanded ? ZG.Color.selected : Color.clear, in: RoundedRectangle(cornerRadius: 10))
    }
}

extension ExpandableRow where Below == EmptyView {
    /// With nothing below the actions.
    init(
        expanded: Bool, toggle: @escaping () -> Void, identifier: String,
        @ViewBuilder label: () -> Label, @ViewBuilder actions: () -> Actions
    ) {
        self.init(
            expanded: expanded, toggle: toggle, identifier: identifier, label: label, actions: actions,
            below: { EmptyView() })
    }
}

/// A small capsule that marks a state of a row, such as "ausgeblendet".
struct MarkLabel: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.system(size: ZG.FontSize.label))
            .foregroundStyle(ZG.Color.muted)
            .padding(.horizontal, ZG.Space.s2)
            .padding(.vertical, 2)
            .tileBackground(in: Capsule())
            .overlay(Capsule().stroke(ZG.Color.line, lineWidth: 1))
    }
}
