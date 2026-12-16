import CoreLocation
import SwiftUI

/// The chosen hit: what it is, the way back to the list and what may become of it.
struct ResultCard: View {
    let hit: SearchHit
    @ObservedObject var search: SearchController
    @ObservedObject var flow: RouteHereFlow
    @ObservedObject var location: LocationService
    /// Opens "Senden an …".
    let sendTo: (SendWhat) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button {
                search.back()
            } label: {
                Label("Zurück", systemImage: "chevron.left")
                    .frame(minHeight: 32)
            }
            .accessibilityIdentifier("search-back")
            Text(SearchTexts.title(hit))
                .font(.headline)
                .accessibilityIdentifier("search-card-title")
            Text(SearchTexts.details(hit))
                .font(.footnote)
                .foregroundStyle(.secondary)
            TargetActions(
                flow: flow, location: location, at: CLLocationCoordinate2D(latitude: hit.lat, longitude: hit.lon),
                placed: false)
            SendPlaceButton(title: MessageTexts.sendTo, identifier: "search-send-to") {
                sendTo(SendWhat(lat: hit.lat, lon: hit.lon, name: SearchTexts.title(hit), town: hit.town))
            }
        }
    }
}

/// A place or a person tapped on the map: the same choices as for a search hit.
struct MapPointCard: View {
    @ObservedObject var flow: RouteHereFlow
    @ObservedObject var location: LocationService
    let point: MapPoint
    /// Opens "Senden an …".
    let sendTo: (SendWhat) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                // The name of a person comes from others.
                Text(verbatim: title)
                    .font(.headline)
                    .accessibilityIdentifier("point-title")
                Spacer()
                Button {
                    flow.dismiss()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                        .frame(minWidth: 32, minHeight: 32)
                }
                .accessibilityIdentifier("point-close")
                .accessibilityLabel("Schließen")
            }
            if !facts.isEmpty {
                Text(verbatim: facts)
                    .font(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("point-facts")
            }
            TargetActions(flow: flow, location: location, at: point.coordinate, placed: point.placed)
            // Where somebody is is theirs to send.
            if point.user == nil {
                SendPlaceButton(title: MessageTexts.sendPointTo, identifier: "point-send-to") {
                    sendTo(SendWhat(lat: point.lat, lon: point.lon))
                }
            }
        }
        .padding(12)
        .frame(maxWidth: 480)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("map-point")
    }

    private var title: String {
        point.title ?? (point.placed ? "Von meinem Standort hierher?" : "Punkt auf der Karte")
    }

    private var facts: String {
        var parts = point.facts.map { [$0] } ?? []
        if let from = location.last, location.knowsPosition {
            let distance = from.distance(from: CLLocation(latitude: point.lat, longitude: point.lon))
            parts.append("\(Format.distance(distance)) Luftlinie")
        }
        return parts.joined(separator: " · ")
    }
}

/// Sends the place of a card, below what else may become of it.
private struct SendPlaceButton: View {
    let title: String
    let identifier: String
    let send: () -> Void

    var body: some View {
        Button(action: send) { SendToLabel(title: title) }
            .buttonStyle(ZGButtonStyle())
            .accessibilityIdentifier(identifier)
    }
}

/// What a chosen place may become. With the position known a route from
/// there, also with the guidance; always a route that begins at the place.
/// With a route on the map, also its next destination.
struct TargetActions: View {
    @ObservedObject var flow: RouteHereFlow
    @ObservedObject var location: LocationService
    let at: CLLocationCoordinate2D
    /// The place is the first waypoint already; only the way from the position is offered.
    let placed: Bool

    private var appends: Bool { !placed && flow.hasRoute }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let message = flow.message {
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(.orange)
                    .accessibilityIdentifier("route-here-message")
            }
            let known = location.knowsPosition
            if known {
                HStack {
                    Button("Route hierher") { flow.routeHere(to: at) }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("route-here")
                    Button("Hierher führen") { flow.guideHere(to: at) }
                        .buttonStyle(ZGButtonStyle(.primary))
                        .accessibilityIdentifier("guide-here")
                    if flow.busy { ProgressView() }
                }
                .disabled(flow.busy)
            }
            if let title = RouteHereFlow.startTitle(placed: placed, hasRoute: flow.hasRoute, guiding: flow.guiding()) {
                Button(title) { flow.startHere(at, placed: placed) }
                    .buttonStyle(known ? ZGButtonStyle() : ZGButtonStyle(.primary))
                    .accessibilityIdentifier("plan-from-here")
            }
            if appends {
                Button("Als nächstes Ziel anhängen") { flow.append(at) }
                    .buttonStyle(ZGButtonStyle())
                    .accessibilityIdentifier("route-here-append")
            }
        }
    }
}
