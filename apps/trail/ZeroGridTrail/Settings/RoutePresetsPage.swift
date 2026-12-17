import SwiftUI

/// "Wegewahl": per sport with settings the sliders a new route starts with, and
/// "Zurücksetzen" to the core's defaults. Every change is stored at once; a route that is
/// there keeps its own values.
struct RoutePresetsPage: View {
    let profiles: [ProfileChoice]
    @ObservedObject var presets: RoutePresets

    var body: some View {
        List {
            ForEach(profiles.filter { !$0.options.isEmpty }, id: \.profile) { choice in
                Section(PlanTexts.profile(choice.profile)) {
                    section(choice)
                }
            }
        }
        .listStyle(.plain)
        .navigationTitle("Wegewahl")
        .navigationBarTitleDisplayMode(.inline)
    }

    @ViewBuilder private func section(_ choice: ProfileChoice) -> some View {
        let options = presets.options(for: choice.profile, specs: choice.options)
        ForEach(choice.options, id: \.key) { spec in
            let value = options[spec.key] ?? spec.default
            OptionSlider(spec: spec, committed: value, identifier: "preset-\(choice.profile)-\(spec.key)") {
                presets.set($0, for: spec, profile: choice.profile)
            }
            // "Zurücksetzen" starts the slider afresh.
            .id("\(choice.profile)-\(spec.key)-\(value)")
        }
        Button("Zurücksetzen") { presets.reset(choice.profile) }
            .buttonStyle(ZGButtonStyle())
            .disabled(options.isEmpty)
            .accessibilityIdentifier("preset-reset-\(choice.profile)")
    }
}
