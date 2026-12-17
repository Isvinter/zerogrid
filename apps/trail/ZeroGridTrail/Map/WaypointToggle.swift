import SwiftUI

/// At the right edge of the map: "Wegpunkte setzen". On, every tap on the map sets a
/// waypoint and waypoints can be dragged; off, a tap chooses a line. Off after every start.
struct WaypointToggle: View {
    @ObservedObject var plan: PlanController

    private var on: Bool { plan.mode == .waypoints }

    var body: some View {
        Button {
            plan.mode = on ? .sections : .waypoints
        } label: {
            let symbol = Image(systemName: "mappin.and.ellipse")
                .font(.title2)
                .foregroundStyle(on ? ZG.Color.onAccent : Color.primary)
                .frame(width: 48, height: 48)
            if on {
                symbol.background(ZG.Color.accent, in: Circle())
            } else {
                symbol.panelBackground(in: Circle())
            }
        }
        .accessibilityIdentifier("waypoint-toggle")
        .accessibilityLabel("Wegpunkte setzen")
        .accessibilityValue(on ? "an" : "aus")
    }
}
