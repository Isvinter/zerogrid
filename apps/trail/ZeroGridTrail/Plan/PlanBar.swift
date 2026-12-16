import SwiftUI

/// The controls of the planning: the profile for the last and all new legs,
/// the guidance, undo and clear, and starting a recording. What a tap on the
/// map does, the switch "Wegpunkte setzen" says.
struct PlanBar: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var guide: GuideController
    @ObservedObject var recording: RecordingController

    var body: some View {
        HStack(spacing: 8) {
            ProfileMenu(plan: plan)

            Spacer(minLength: 0)

            // Only with a route to guide along.
            if plan.plan != nil || guide.active {
                Button {
                    guide.toggle()
                } label: {
                    Text("Führen")
                        .fontWeight(.semibold)
                        .foregroundStyle(guide.active ? ZG.Color.onAccent : ZG.Color.accent)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 40)
                        .tileBackground(
                            in: RoundedRectangle(cornerRadius: 10), fill: guide.active ? ZG.Color.accent : nil)
                }
                .accessibilityIdentifier("guide-toggle")
                .accessibilityValue(guide.active ? "an" : "aus")
            }

            // Without waypoints "● Aufzeichnen" takes the room of undo and clear, which would be off.
            if !(canRecord && !editsWaypoints) {
                iconButton("arrow.uturn.backward", label: "Rückgängig", identifier: "plan-undo") { plan.undo() }
                iconButton("delete.left", label: "Leeren", identifier: "plan-clear") { plan.clear() }
            }
            if canRecord {
                recordButton
            }
        }
        .foregroundStyle(Color.primary)
    }

    /// Nothing is recorded, and neither the card to start nor the one to save is open.
    private var canRecord: Bool {
        !recording.active && recording.ended == nil && !recording.choosingActivity
    }

    /// "● Aufzeichnen"; beside waypoints only the sign, in a round button.
    private var recordButton: some View {
        Button {
            recording.requestStart()
        } label: {
            if editsWaypoints {
                Image(systemName: "record.circle")
                    .font(.title3)
                    .foregroundStyle(Color(TrackOverlay.recordingColor))
                    .frame(width: 40, height: 40)
                    .tileBackground(in: Circle())
            } else {
                Text("● Aufzeichnen")
                    .fontWeight(.semibold)
                    .foregroundStyle(Color(TrackOverlay.recordingColor))
                    .lineLimit(1)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 40)
                    .tileBackground(in: RoundedRectangle(cornerRadius: 10))
            }
        }
        .accessibilityIdentifier("record")
        .accessibilityLabel("Aufzeichnen")
    }

    /// Undo and clear change the waypoints of the route: off without any, also with a track
    /// open. With "Wegpunkte setzen" off they stay on for the legs of a route.
    private var editsWaypoints: Bool {
        !plan.request.waypoints.isEmpty
    }

    private func iconButton(
        _ symbol: String, label: String, identifier: String, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                // Its own colour: the bar's primary would hide that the button is off.
                .foregroundStyle(editsWaypoints ? Color.primary : Color(.tertiaryLabel))
                .frame(width: 40, height: 40)
                .tileBackground(in: RoundedRectangle(cornerRadius: 10))
        }
        .disabled(!editsWaypoints)
        .accessibilityIdentifier(identifier)
        .accessibilityLabel(label)
    }
}

/// The menu of a waypoint: end a stage here, or take the waypoint away.
struct WaypointMenu: ViewModifier {
    @ObservedObject var plan: PlanController
    @ObservedObject var guide: GuideController

    func body(content: Content) -> some View {
        let index = plan.menuWaypoint ?? 0
        content.confirmationDialog(
            "Wegpunkt \(index + 1)",
            isPresented: Binding(get: { plan.menuWaypoint != nil }, set: { if !$0 { plan.menuWaypoint = nil } }),
            titleVisibility: .visible
        ) {
            if plan.canMarkStageEnd {
                Button(plan.endsStage(index) ? "Kein Etappenende mehr" : "Etappenende hier") {
                    plan.toggleStageEnd(index)
                }
            }
            if plan.plan != nil {
                Button("Ab hier führen") { guide.startFromWaypoint(index) }
            }
            Button("Entfernen", role: .destructive) { plan.removeWaypoint(index) }
            Button("Abbrechen", role: .cancel) {}
        }
    }
}
