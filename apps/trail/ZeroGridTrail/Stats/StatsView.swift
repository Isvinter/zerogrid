import SwiftUI

/// "Statistik": the figures of the tours of a period, the bars, the sports,
/// the records and the milestones. Every number comes from the core through
/// `StatsController` and is worded by `StatsTexts`; the page only lays out.
struct StatsView: View {
    @ObservedObject var stats: StatsController
    /// Opens the tour of a record; called once the page is asked to close.
    let openTour: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    /// The year the segment of the year stands for: the one shown last.
    @State private var lastYear: Int

    /// The segments of the period; "year" stands for `lastYear`.
    private enum PeriodChoice: String, Hashable {
        case weeks, year, all
    }

    init(stats: StatsController, openTour: @escaping (String) -> Void) {
        self.stats = stats
        self.openTour = openTour
        let year: Int
        if case .year(let shown) = stats.period {
            year = shown
        } else {
            year = Calendar.current.component(.year, from: Date())
        }
        _lastYear = State(initialValue: year)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: ZG.Space.s4) {
                    content
                }
                .padding(ZG.Space.s4)
            }
            .liveBar()
            .background(ZG.Color.ground.ignoresSafeArea())
            .navigationTitle("Statistik")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                // A load runs: shown in the bar, so that the page below does not move.
                ToolbarItem(placement: .cancellationAction) {
                    if stats.loading {
                        ProgressView()
                            .accessibilityLabel("Statistik wird geladen")
                            .accessibilityIdentifier("stats-progress")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig") { dismiss() }
                        .accessibilityIdentifier("stats-done")
                }
            }
        }
        .onAppear { stats.appeared() }
        .onDisappear { stats.disappeared() }
        .onChange(of: stats.period) { period in
            if case .year(let year) = period { lastYear = year }
        }
    }

    // MARK: - States

    /// Nothing of an answer shows unless the controller holds one (`shown`):
    /// before it only the progress, the error or the empty state.
    @ViewBuilder private var content: some View {
        if let shown = stats.shown, StatsTexts.isEmpty(shown) {
            Text("Noch keine Touren. Zeichne eine Tour auf, dann erscheint hier deine Statistik.")
                .font(.system(size: ZG.FontSize.body))
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("stats-empty")
        } else {
            periodControls
            if let failure = stats.failure {
                VStack(alignment: .leading, spacing: ZG.Space.s2) {
                    Text(Self.failureText(failure))
                        .font(.system(size: ZG.FontSize.body))
                        .foregroundStyle(ZG.Color.danger)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("stats-error")
                    Button("Erneut versuchen") { stats.choose(stats.period) }
                        .buttonStyle(ZGButtonStyle())
                        .disabled(stats.loading)
                        .accessibilityIdentifier("stats-retry")
                }
            } else if let shown = stats.shown, let period = stats.shownPeriod {
                // Until the answer for the choice arrives, the figures before it are dimmed:
                // they may be of another period or measure.
                figures(shown, period: period)
                    .opacity(stats.loading ? 0.4 : 1)
            } else {
                ProgressView()
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, ZG.Space.s4)
            }
        }
    }

    private static func failureText(_ failure: String) -> String {
        "Die Statistik konnte nicht geladen werden: \(failure)"
    }

    // MARK: - Period

    private var choice: PeriodChoice {
        switch stats.period {
        case .weeks: .weeks
        case .year: .year
        case .all: .all
        }
    }

    private func choose(_ choice: PeriodChoice) {
        switch choice {
        case .weeks: stats.choose(StatsPeriod.weeks)
        case .year: stats.choose(StatsPeriod.year(lastYear))
        case .all: stats.choose(StatsPeriod.all)
        }
    }

    private var periodControls: some View {
        HStack(spacing: ZG.Space.s2) {
            SegmentedBar(
                [(PeriodChoice.weeks, "4 Wochen"), (PeriodChoice.year, String(lastYear)), (PeriodChoice.all, "Gesamt")],
                selection: Binding(get: { choice }, set: { choose($0) }),
                identifier: { "stats-period-\($0.rawValue)" })
            if case .year = stats.period {
                Button("‹") { stats.step(-1) }
                    .buttonStyle(ZGButtonStyle(compact: true))
                    .disabled(!stats.canStep(-1))
                    .accessibilityLabel("Jahr davor")
                    .accessibilityIdentifier("stats-year-back")
                Button("›") { stats.step(1) }
                    .buttonStyle(ZGButtonStyle(compact: true))
                    .disabled(!stats.canStep(1))
                    .accessibilityLabel("Jahr danach")
                    .accessibilityIdentifier("stats-year-next")
            }
        }
    }

    // MARK: - Figures

    @ViewBuilder private func figures(_ shown: TourStats, period: StatsPeriod) -> some View {
        if let waiting = StatsTexts.waiting(shown.waiting) {
            Text(waiting)
                .font(.system(size: ZG.FontSize.body))
                .foregroundStyle(ZG.Color.muted)
                .accessibilityIdentifier("stats-waiting")
        }
        tiles(shown, period: period)
        section("Aktivität") {
            SegmentedBar(
                StatsMetric.allCases.map { ($0, $0.title) },
                selection: Binding(get: { stats.metric }, set: { stats.choose($0) }),
                identifier: { "stats-metric-\($0.rawValue)" })
            StatsChart(
                bars: shown.bars, labels: stats.barLabels, metric: stats.metric,
                labelEvery: Self.labelEvery(period, count: shown.bars.count))
                .padding(ZG.Space.s3)
                .tileBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.tile))
        }
        if !shown.sports.isEmpty {
            section("Sportarten") {
                ForEach(shown.sports, id: \.activity) { sport in
                    sportRow(sport, of: shown.sports)
                }
            }
        }
        if !shown.records.isEmpty {
            section("Persönliche Rekorde", note: "immer gesamt") {
                ForEach(Array(shown.records.enumerated()), id: \.offset) { entry in
                    recordRow(entry.element)
                }
            }
        }
        if !shown.milestones.isEmpty {
            section("Meilensteine", note: "immer gesamt") {
                ForEach(Array(shown.milestones.enumerated()), id: \.offset) { entry in
                    milestoneRow(entry.element)
                }
            }
        }
    }

    private func tiles(_ shown: TourStats, period: StatsPeriod) -> some View {
        let sums = shown.sums
        let before = { (value: (StatsSums) -> String) in Self.previousNotes(shown, period: period, value: value) }
        return Grid(horizontalSpacing: ZG.Space.s2, verticalSpacing: ZG.Space.s2) {
            GridRow {
                StatsTile(
                    label: "Distanz", value: Format.totalKilometresParts(sums.distanceM),
                    notes: before { Format.totalKilometres($0.distanceM) }, identifier: "stats-tile-distance")
                StatsTile(
                    label: "Aufstieg", value: (Format.metresNumber(sums.ascentM), "m"),
                    notes: ["Abstieg \(Format.elevation(sums.descentM))"] + before { Format.elevation($0.ascentM) },
                    identifier: "stats-tile-ascent")
            }
            GridRow {
                StatsTile(
                    label: "In Bewegung", value: Format.hoursParts(sums.movingS),
                    notes: ["Pausen \(Format.hours(sums.pauseS))"] + before { Format.hours($0.movingS) },
                    identifier: "stats-tile-moving")
                StatsTile(
                    label: "Touren", value: (Format.whole(Double(sums.tours)), ""),
                    notes: before { Format.whole(Double($0.tours)) }, identifier: "stats-tile-tours")
            }
            // Alone in the left column: the net energy, "–" without a value, never 0.
            GridRow {
                StatsTile(
                    label: "Energie", value: StatsTexts.energyValue(sums.energyKcal),
                    notes: StatsTexts.energyNotes(sums, body: shown.body)
                        + before { StatsTexts.energyText($0.energyKcal) ?? "–" },
                    identifier: "stats-tile-energy")
            }
        }
    }

    /// The note of the period before, if the period has one: "2025: 1.210 m".
    private static func previousNotes(
        _ shown: TourStats, period: StatsPeriod, value: (StatsSums) -> String
    ) -> [String] {
        guard let previous = shown.previous, let note = StatsTexts.previousNote(period, value: value(previous))
        else { return [] }
        return [note]
    }

    /// Every how many bars one is labelled: each 7th of the four weeks, every
    /// month of a year, the years thinned out to about six labels.
    private static func labelEvery(_ period: StatsPeriod, count: Int) -> Int {
        switch period {
        case .weeks: 7
        case .year: 1
        case .all: count <= 8 ? 1 : (count + 5) / 6
        }
    }

    // MARK: - Rows

    private func sportRow(_ sport: StatsSport, of sports: [StatsSport]) -> some View {
        VStack(alignment: .leading, spacing: ZG.Space.s1) {
            Text(Activity.name(sport.activity))
                .font(.system(size: ZG.FontSize.body, weight: .semibold))
                .foregroundStyle(ZG.Color.text)
            ShareBar(share: StatsTexts.sportShare(sport, of: sports, metric: stats.metric))
            Text(StatsTexts.sportFacts(sport))
                .font(.system(size: ZG.FontSize.label))
                .monospacedDigit()
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("stats-sport-\(sport.activity)")
    }

    /// The whole row opens the tour: the page closes, then the tour opens below it.
    private func recordRow(_ record: StatsRecord) -> some View {
        let title = StatsTexts.recordTitle(record)
        let value = StatsTexts.recordValue(record)
        let name = StatsTexts.recordName(record, date: Self.day)
        let identifier = record.activity.map { "stats-record-\($0)-\(record.kind)" } ?? "stats-record-\(record.kind)"
        let openLabel = "\(title) öffnen"
        let valueLabel = "\(value) · \(name)"
        return Button {
            dismiss()
            openTour(record.tour)
        } label: {
            HStack(alignment: .center, spacing: ZG.Space.s2) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: ZG.FontSize.body))
                        .foregroundStyle(ZG.Color.text)
                    Text(name)
                        .font(.system(size: ZG.FontSize.label))
                        .foregroundStyle(ZG.Color.muted)
                        .lineLimit(1)
                }
                Spacer(minLength: ZG.Space.s2)
                Text(value)
                    .font(.system(size: ZG.FontSize.body, weight: .semibold))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.text)
                    .lineLimit(1)
                Image(systemName: "chevron.right")
                    .font(.system(size: ZG.FontSize.label))
                    .foregroundStyle(ZG.Color.muted)
            }
            .padding(.horizontal, ZG.Space.s3)
            .padding(.vertical, ZG.Space.s2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .tileBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.tile))
            .contentShape(RoundedRectangle(cornerRadius: ZG.Radius.tile))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(identifier)
        .accessibilityLabel(openLabel)
        .accessibilityValue(valueLabel)
    }

    private func milestoneRow(_ milestone: StatsMilestone) -> some View {
        let identifier = milestone.ladder == "distance_of"
            ? "stats-ladder-distance_of-\(milestone.activity ?? "other")" : "stats-ladder-\(milestone.ladder)"
        return VStack(alignment: .leading, spacing: 2) {
            if let reached = StatsTexts.milestoneReached(milestone, date: Self.day) {
                Text(reached)
                    .font(.system(size: ZG.FontSize.body))
                    .foregroundStyle(ZG.Color.accent)
            }
            if let next = StatsTexts.milestoneNext(milestone) {
                Text(next)
                    .font(.system(size: ZG.FontSize.label))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(identifier)
    }

    private func section<Content: View>(
        _ title: String, note: String? = nil, @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: ZG.Space.s2) {
            HStack(alignment: .firstTextBaseline) {
                Text(title)
                    .font(.system(size: ZG.FontSize.body, weight: .semibold))
                    .foregroundStyle(ZG.Color.text)
                    .accessibilityAddTraits(.isHeader)
                if let note {
                    Spacer()
                    Text(note)
                        .font(.system(size: ZG.FontSize.label))
                        .foregroundStyle(ZG.Color.muted)
                }
            }
            content()
        }
    }

    /// "12.03.2026": the day of a tour or of a milestone.
    private static func day(_ ms: Int64) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "de_DE")
        formatter.dateFormat = "dd.MM.yyyy"
        return formatter.string(from: Date(timeIntervalSince1970: Double(ms) / 1000))
    }
}

/// A figure of the statistics: its label, the value with its unit beside, and
/// small lines below (the second value, the period before).
struct StatsTile: View {
    let label: String
    /// The number and its unit apart; an empty unit for a count.
    let value: (String, String)
    let notes: [String]
    let identifier: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label)
                .font(.system(size: ZG.FontSize.label))
                .foregroundStyle(ZG.Color.muted)
                .lineLimit(1)
            HStack(alignment: .firstTextBaseline, spacing: 3) {
                Text(value.0)
                    .font(.system(size: ZG.FontSize.title, weight: .semibold, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.text)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                if !value.1.isEmpty {
                    Text(value.1)
                        .font(.system(size: ZG.FontSize.label))
                        .foregroundStyle(ZG.Color.muted)
                        .lineLimit(1)
                }
            }
            ForEach(Array(notes.enumerated()), id: \.offset) { entry in
                Text(entry.element)
                    .font(.system(size: ZG.FontSize.label))
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(.horizontal, ZG.Space.s3)
        .padding(.vertical, ZG.Space.s2)
        .tileBackground(in: RoundedRectangle(cornerRadius: ZG.Radius.tile))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(identifier)
    }
}

/// The bar of a sport: its share of the largest one, on a faint track.
private struct ShareBar: View {
    /// 0...1, from `StatsTexts.sportShare`.
    let share: Double

    var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(ZG.Color.line)
                Capsule()
                    .fill(ZG.Color.accent)
                    .frame(width: geometry.size.width * share)
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}
