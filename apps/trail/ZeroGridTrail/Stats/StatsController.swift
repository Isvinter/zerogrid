import Combine
import Foundation

/// Numbers the loads of the statistics: only the latest one may show its answer.
struct StatsLoadNumbers {
    private(set) var latest = 0

    /// The number of a load that starts now; every earlier one is outdated.
    mutating func next() -> Int {
        latest += 1
        return latest
    }

    func isLatest(_ number: Int) -> Bool { number == latest }

    /// The account changed: no load started so far may show anything.
    mutating func voidAll() { latest += 1 }
}

/// At most one recompute pass at a time; a request while one runs asks for
/// exactly one more after it, however often it comes.
struct StatsRefreshGate {
    private(set) var running = false
    private var again = false

    /// Whether the caller starts a pass now.
    mutating func request() -> Bool {
        if running {
            again = true
            return false
        }
        running = true
        return true
    }

    /// A pass ended: whether the caller starts the one asked for meanwhile.
    mutating func finished() -> Bool {
        if again {
            again = false
            return true
        }
        running = false
        return false
    }
}

/// The statistics page of the tours: what it asks the core for and what it
/// shows. The core's calls run off the main thread; the pass that computes the
/// values of old tours runs in the background whenever they may be stale.
@MainActor
final class StatsController: ObservableObject {
    @Published private(set) var period: StatsPeriod
    @Published private(set) var metric: StatsMetric = .time
    /// nil: nothing to show yet.
    @Published private(set) var shown: TourStats?
    /// The period `shown` belongs to.
    @Published private(set) var shownPeriod: StatsPeriod?
    @Published private(set) var loading = false
    @Published private(set) var failure: String?
    /// A recompute pass gave tours new values (recomputed, new building blocks, terrain): the energy of an
    /// open tour may be another. On the main thread, after the pass.
    var onValuesChanged: (() -> Void)?

    private let statistics: @Sendable (StatsQuery) throws -> TourStats
    private let refresh: @Sendable () throws -> ValuesRefreshInfo
    private let now: () -> Date
    private let calendar: Calendar
    private var loads = StatsLoadNumbers()
    private var refreshes = StatsRefreshGate()
    /// The page is on screen.
    private var open = false
    /// The time and the first year the bars of `shown` were asked with, for their labels.
    private var shownNow = Date()
    private var shownFirstYear: Int?
    private var bodyWatch: AnyCancellable?

    /// The calls into the core, replaceable in tests. `bodyChanges`: the body data changed (on this device
    /// or by a sync round, a password unlock), on the main thread; the open page shows the energy of the new data.
    init(
        statistics: @escaping @Sendable (StatsQuery) throws -> TourStats,
        refresh: @escaping @Sendable () throws -> ValuesRefreshInfo,
        bodyChanges: AnyPublisher<Void, Never> = Empty<Void, Never>().eraseToAnyPublisher(),
        now: @escaping () -> Date = Date.init, calendar: Calendar = .current
    ) {
        self.statistics = statistics
        self.refresh = refresh
        self.now = now
        self.calendar = calendar
        period = .year(calendar.component(.year, from: now()))
        bodyWatch = bodyChanges.sink { [weak self] in self?.toursChanged() }
    }

    convenience init(core: CoreApp, bodyChanges: AnyPublisher<Void, Never> = Empty<Void, Never>().eraseToAnyPublisher()) {
        self.init(
            statistics: { [core] query in try core.tourStatistics(query: query) },
            refresh: { [core] in try core.refreshTourValues() }, bodyChanges: bodyChanges)
    }

    /// A recompute pass runs; for the tests.
    var refreshing: Bool { refreshes.running }

    /// One label per bar of `shown`.
    var barLabels: [String] {
        guard let shownPeriod else { return [] }
        return StatsPeriods.barLabels(shownPeriod, now: shownNow, firstYear: shownFirstYear, calendar: calendar)
    }

    /// The page opened.
    func appeared() {
        open = true
        load()
    }

    func disappeared() {
        open = false
    }

    func choose(_ period: StatsPeriod) {
        self.period = period
        if open { load() }
    }

    /// The core orders the sports by the metric: a new one asks again.
    func choose(_ metric: StatsMetric) {
        self.metric = metric
        if open { load() }
    }

    /// Whether the year shown can move `by` years: "‹" and "›" of the page.
    func canStep(_ by: Int) -> Bool {
        StatsPeriods.canStep(period, by: by, now: now(), firstYear: knownFirstYear, calendar: calendar)
    }

    /// The year shown moves `by` years, as far as there are tours.
    func step(_ by: Int) {
        guard case .year(let year) = period, canStep(by) else { return }
        choose(.year(year + by))
    }

    /// The account changed: nothing of the previous one may show, not even
    /// from a load that runs; the page starts over with its defaults.
    func reset() {
        loads.voidAll()
        period = .year(calendar.component(.year, from: now()))
        metric = .time
        shown = nil
        shownPeriod = nil
        shownFirstYear = nil
        failure = nil
        loading = false
        if open { load() }
    }

    /// Tours may have come or changed: the core computes the values that are
    /// missing or old, in the background; the open page follows if it did.
    func valuesMayBeStale() {
        guard refreshes.request() else { return }
        runRefresh()
    }

    /// A sync round brought, changed or deleted tours: the open page shows
    /// them, also when the recompute pass after the round writes nothing.
    func toursChanged() {
        if open { load() }
    }

    // MARK: - Loading

    /// The year of the account's first tour, as far as an answer told it.
    private var knownFirstYear: Int? {
        shown?.firstTourMs.map { StatsPeriods.year(of: $0, calendar: calendar) }
    }

    private func load(firstYear: Int? = nil) {
        let number = loads.next()
        let period = period
        let date = now()
        let firstYear = firstYear ?? knownFirstYear
        let query = StatsPeriods.query(period, metric: metric, now: date, firstYear: firstYear, calendar: calendar)
        let statistics = statistics
        loading = true
        Task { [weak self] in
            let result = await Task.detached(priority: .userInitiated) {
                Result { try statistics(query) }
            }.value
            self?.answered(result, number: number, period: period, query: query, now: date, firstYear: firstYear)
        }
    }

    private func answered(
        _ result: Result<TourStats, Error>, number: Int, period: StatsPeriod, query: StatsQuery, now date: Date,
        firstYear: Int?
    ) {
        guard loads.isLatest(number) else { return }
        switch result {
        case .success(let stats):
            // "Gesamt" asked without knowing the first year: the bars start too late; ask again.
            if case .all = period, let first = stats.firstTourMs.map({ StatsPeriods.year(of: $0, calendar: calendar) }),
                let asked = query.bars.first.map({ StatsPeriods.year(of: $0.fromMs, calendar: calendar) }),
                first < asked
            {
                load(firstYear: first)
                return
            }
            shown = stats
            shownPeriod = period
            shownNow = date
            shownFirstYear = firstYear
            failure = nil
        case .failure(let error):
            // No old numbers under the message.
            shown = nil
            shownPeriod = nil
            failure = describe(error)
        }
        loading = false
    }

    // MARK: - Recomputing

    /// The pass runs detached at low priority; nothing on the main actor waits
    /// for it, so that it does not lift its priority.
    private func runRefresh() {
        let refresh = refresh
        Task.detached(priority: .utility) { [weak self] in
            let result = Result { try refresh() }
            await self?.refreshed(result)
        }
    }

    private func refreshed(_ result: Result<ValuesRefreshInfo, Error>) {
        switch result {
        case .success(let info):
            let changed = info.recomputed > 0 || info.terrain > 0
            if open && (changed || (shown?.waiting ?? 0) > 0) { load() }
            if changed || info.upgraded > 0 { onValuesChanged?() }
        case .failure(let error):
            print("statistics: recomputing the values of the tours failed: \(describe(error))")
            // Tours before the failing one may have new values already: the open tour is read again.
            onValuesChanged?()
        }
        if refreshes.finished() { runRefresh() }
    }
}
