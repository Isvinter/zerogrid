import SwiftUI

/// "Route" at the half step: the sliders of the map, the settings of the profile (closed under
/// "Wegewahl"), the elevation profile, the legend, the figures, the stages and saving.
struct RoutePanel: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var presets: RoutePresets
    /// Not observed: `LookSliders` observes it, so that the page does not redraw with every fix.
    let map: MapController
    @Environment(\.colorScheme) private var colorScheme
    /// Closed each time the page opens.
    @State private var optionsOpen = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Also without a route: "Relief" and "Hangneigung" are wanted on the way, too.
            LookSliders(controller: map)
            if let notice = plan.notice {
                Text(notice)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityIdentifier("plan-notice")
            }
            if plan.profile == "manual" {
                Text("Manuell: gerade Linien zwischen den Wegpunkten.")
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.muted)
            }
            if !plan.optionSpecs.isEmpty {
                routeOptions
            }
            if let result = plan.plan {
                if hasElevation(result) {
                    ProfileChart(plan: result, cursor: plan.cursor) { plan.showCursor($0) }
                        .frame(height: 140)
                }
                legend(result)
                stats(result.total)
                if result.stages.count > 1 {
                    stages(result)
                }
                let notes = notes(result.total)
                if !notes.isEmpty {
                    Text(notes)
                        .font(.footnote)
                        .foregroundStyle(ZG.Color.muted)
                        .accessibilityIdentifier("plan-note")
                }
                SaveButtons(plan: plan)
            }
        }
        .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 12, trailing: 12))
    }

    /// "Wegewahl", a row that opens to the sliders; "angepasst" beside it while the form
    /// differs from the preset of its profile.
    private var routeOptions: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            HStack(spacing: ZG.Space.s2) {
                Button {
                    optionsOpen.toggle()
                } label: {
                    HStack(spacing: ZG.Space.s2) {
                        Text("Wegewahl")
                            .foregroundStyle(ZG.Color.text)
                        Image(systemName: optionsOpen ? "chevron.up" : "chevron.down")
                            .font(.caption)
                            .foregroundStyle(ZG.Color.muted)
                        Spacer(minLength: 0)
                    }
                    .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("route-options")
                .accessibilityValue(optionsOpen ? "aufgeklappt" : "")
                if differs {
                    MarkLabel("angepasst")
                        .accessibilityIdentifier("route-options-changed")
                }
            }
            if optionsOpen {
                ProfileOptions(plan: plan)
            }
        }
    }

    /// The form differs from the preset of its profile; a missing value is the core's default.
    private var differs: Bool {
        let specs = plan.optionSpecs
        return RoutePresets.differs(plan.options, preset: presets.options(for: plan.profile, specs: specs), specs: specs)
    }

    private func swatch(_ hex: String) -> some View {
        RoundedRectangle(cornerRadius: 2)
            .fill(Color(UIColor(hex: colorScheme == .dark ? RouteOverlay.readableOnBlack(hex) : hex)))
            .frame(width: 12, height: 12)
    }

    /// One entry per profile that occurs in the route, in order.
    private func legend(_ result: PlanResult) -> some View {
        var seen: [(profile: String, color: String)] = []
        for leg in result.legs where !seen.contains(where: { $0.profile == leg.profile }) {
            seen.append((leg.profile, leg.color))
        }
        return HStack(spacing: 12) {
            ForEach(seen, id: \.profile) { entry in
                HStack(spacing: 4) {
                    swatch(entry.color)
                    Text(PlanTexts.profile(entry.profile))
                }
            }
        }
        .font(.caption)
    }

    private func stats(_ total: PlanTotals) -> some View {
        var rows = [("Distanz", Format.distance(total.distanceM))]
        if let ascent = total.ascentM, let descent = total.descentM {
            rows.append(("Aufstieg", Format.elevation(ascent)))
            rows.append(("Abstieg", Format.elevation(descent)))
            rows.append(("Höhe min / max", "\(Format.elevation(total.minEleM)) / \(Format.elevation(total.maxEleM))"))
        }
        if let time = total.timeS { rows.append(("Zeit", Format.hours(time))) }
        return VStack(spacing: 4) {
            ForEach(rows, id: \.0) { row in
                HStack {
                    Text(row.0)
                        .foregroundStyle(ZG.Color.muted)
                    Spacer()
                    Text(row.1)
                        .monospacedDigit()
                }
            }
        }
        .font(.callout)
    }

    /// One row per stage, only when there are several.
    private func stages(_ result: PlanResult) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(result.stages.enumerated()), id: \.offset) { index, stage in
                HStack(spacing: 4) {
                    ForEach(stage.colors, id: \.self) { swatch($0) }
                    Text("Etappe \(index + 1)")
                    Spacer()
                    Text(stageText(stage))
                        .monospacedDigit()
                        .foregroundStyle(ZG.Color.muted)
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("plan-stage-\(index + 1)")
            }
        }
        .font(.callout)
    }

    private func stageText(_ stage: StageSummary) -> String {
        var parts = [Format.distance(stage.distanceM)]
        if let ascent = stage.ascentM, let descent = stage.descentM {
            parts.append("↑ \(Format.elevation(ascent)) ↓ \(Format.elevation(descent))")
        }
        if let time = stage.timeS { parts.append(Format.hours(time)) }
        return parts.joined(separator: " · ")
    }

    /// False for a route over packages without terrain: no sample has a height.
    private func hasElevation(_ result: PlanResult) -> Bool {
        result.elevation.contains { $0.ele != nil }
    }

    private func notes(_ total: PlanTotals) -> String {
        var notes: [String] = []
        if total.failedLegs > 0 { notes.append("Ohne \(total.failedLegs) nicht berechnete Teilstücke.") }
        if total.ascentM == nil { notes.append("Keine Höhendaten für diese Route.") }
        return notes.joined(separator: " ")
    }
}
