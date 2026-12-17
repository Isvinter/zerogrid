import SwiftUI

/// The lower step of the sheet: during a recording its activity, time,
/// distance, ascent and speed; otherwise the totals of the route or what to
/// do. Below, the controls of the planning and "Aufzeichnen".
struct SheetSummary: View {
    @ObservedObject var plan: PlanController
    @ObservedObject var guide: GuideController
    @ObservedObject var recording: RecordingController
    @ObservedObject var trip: TripController

    var body: some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            Group {
                if recording.active {
                    recordingLines
                } else if plan.selectedLeg != nil, plan.plan != nil {
                    // A chosen leg takes the place of the totals, at the same height.
                    LegSummary(plan: plan)
                } else {
                    totals
                }
            }
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            PlanBar(plan: plan, guide: guide, recording: recording)
        }
    }

    /// "● Wandern · 1:42 h", below "7,30 km · ↑ 412 m · 4,6 km/h".
    private var recordingLines: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 6) {
                Image(systemName: recording.paused ? "pause.fill" : "circle.fill")
                    .font(.system(size: recording.paused ? 10 : 8))
                    .foregroundStyle(recording.paused ? ZG.Color.muted : Color(TrackOverlay.recordingColor))
                    .accessibilityLabel(recording.paused ? "Pausiert" : "Aufzeichnung läuft")
                Text("\(Activity.name(recording.activity)) ·")
                Text(Format.hours(recording.info.movingS))
                    .accessibilityIdentifier("recording-time")
            }
            .font(.footnote)
            .foregroundStyle(ZG.Color.muted)
            HStack(spacing: 6) {
                Text(Format.distance(recording.info.distanceM))
                    .accessibilityIdentifier("recording-distance")
                Text("·")
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityHidden(true)
                Text("↑ \(Format.elevation(recording.info.ascentM))")
                    .accessibilityIdentifier("recording-ascent")
                Text("·")
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityHidden(true)
                Text(speedText)
                    .accessibilityIdentifier("recording-speed")
            }
            .font(.headline)
        }
        .monospacedDigit()
        .lineLimit(1)
        .minimumScaleFactor(0.7)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("recording-bar")
    }

    /// The speed of the last fix; "–" without one.
    private var speedText: String {
        guard let speed = trip.info.speedMps else { return "–" }
        return "\(Format.kmhNumber(speed)) km/h"
    }

    /// Distance, ascent and time; before there is a route, what to do.
    private var totals: some View {
        HStack(spacing: 8) {
            Text(totalsText)
                .font(plan.plan == nil ? .callout : .headline)
                .monospacedDigit()
                // The hint without a route may take two lines.
                .lineLimit(plan.plan == nil ? 2 : 1)
                .minimumScaleFactor(0.7)
                .accessibilityIdentifier("plan-totals")
            if plan.planning {
                ProgressView()
            }
            Spacer(minLength: 0)
        }
        .frame(minHeight: 22)
    }

    private var totalsText: String {
        guard let total = plan.plan?.total else {
            return plan.picking
                ? "Tippen auf die Karte setzt einen Wegpunkt."
                : "Halte den Finger auf die Karte oder schalte „Wegpunkte setzen“ ein."
        }
        var parts = [Format.distance(total.distanceM)]
        if let ascent = total.ascentM { parts.append("↑ \(Format.elevation(ascent))") }
        if let time = total.timeS { parts.append(Format.hours(time)) }
        return parts.joined(separator: "  ·  ")
    }
}
