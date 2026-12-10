import Charts
import SwiftUI

/// The bars of "Aktivität": one per day, month or year, high by the measure
/// chosen. Without a filled bar the area keeps its height, so the page does
/// not jump.
struct StatsChart: View {
    let bars: [StatsBar]
    /// One label per bar, as `StatsController.barLabels` gives them.
    let labels: [String]
    let metric: StatsMetric
    /// Every how many bars one is labelled, counted back from the last one.
    let labelEvery: Int

    private struct Item: Identifiable {
        let id: Int
        /// The bar's place as a category, so that each bar has its own slot.
        let key: String
        /// In the unit shown (`StatsTexts.chartValue`).
        let value: Double
    }

    private var items: [Item] {
        bars.enumerated().map { entry in
            Item(
                id: entry.offset, key: String(entry.offset),
                value: StatsTexts.chartValue(entry.element, metric: metric))
        }
    }

    /// The bars that get a label: the last one and every `labelEvery`-th before it.
    private var labelledKeys: [String] {
        let step = max(labelEvery, 1)
        let last = bars.count - 1
        return bars.indices.filter { (last - $0) % step == 0 }.map(String.init)
    }

    var body: some View {
        let items = items
        // Without any value the axis would only repeat its zero: no labels then.
        let labelled = items.contains { $0.value > 0 }
        Chart {
            ForEach(items) { item in
                BarMark(x: .value("Zeitraum", item.key), y: .value(metric.title, item.value))
                    .foregroundStyle(ZG.Color.accent)
                    .cornerRadius(2)
            }
        }
        .chartLegend(.hidden)
        .chartXAxis {
            AxisMarks(values: labelledKeys) { value in
                AxisValueLabel {
                    if let key = value.as(String.self), let index = Int(key), labels.indices.contains(index) {
                        Text(labels[index])
                            .font(.system(size: ZG.FontSize.label))
                            .foregroundStyle(ZG.Color.muted)
                    }
                }
            }
        }
        .chartYAxis {
            AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { value in
                AxisGridLine()
                    .foregroundStyle(ZG.Color.line)
                AxisValueLabel {
                    if labelled, let amount = value.as(Double.self) {
                        Text(StatsTexts.axisText(amount, metric: metric))
                            .font(.system(size: ZG.FontSize.label))
                            .foregroundStyle(ZG.Color.muted)
                    }
                }
            }
        }
        .frame(height: 160)
        .accessibilityElement(children: .ignore)
        .accessibilityIdentifier("stats-chart")
        .accessibilityLabel("Balkendiagramm der Aktivität")
        .accessibilityValue(filledText(items))
    }

    /// "3 Balken mit Wert": how many bars have anything, for VoiceOver and the tests.
    private func filledText(_ items: [Item]) -> String {
        let filled = items.filter { $0.value > 0 }.count
        return "\(filled) von \(items.count) Balken mit Wert"
    }
}
