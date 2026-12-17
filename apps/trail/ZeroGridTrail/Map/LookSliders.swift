import SwiftUI

/// "Hangneigung" with the winter map and "Relief" with the dark one; nothing otherwise. On top
/// of the page "Route" and on the page "Darstellung", which so show the same value. It observes
/// the map itself, so that the views around it do not redraw with every fix of the GPS.
struct LookSliders: View {
    @ObservedObject var controller: MapController

    var body: some View {
        if controller.base == .winter || controller.dark {
            VStack(alignment: .leading, spacing: ZG.Space.s2) {
                if controller.base == .winter {
                    row("Hangneigung", value: $controller.slopeOpacity, identifier: "slope-opacity")
                }
                if controller.dark {
                    row("Relief", value: $controller.reliefStrength, identifier: "relief-strength")
                }
            }
        }
    }

    private func row(_ title: String, value: Binding<Double>, identifier: String) -> some View {
        HStack {
            Text(title)
                .font(.callout)
            Slider(value: value, in: 0...1)
                .accessibilityIdentifier(identifier)
                .accessibilityLabel(title)
        }
    }
}
