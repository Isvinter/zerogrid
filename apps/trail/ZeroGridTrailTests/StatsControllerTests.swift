import Combine
import XCTest
@testable import ZeroGridTrail

/// A stand-in for the core's statistics calls. Each call has its index from 0;
/// a held call waits for `release` on its own thread, so that the test sees
/// what happens while it runs.
private final class FakeStatsCore: @unchecked Sendable {
    private let lock = NSLock()
    private var _queries: [StatsQuery] = []
    private var _answered = 0
    private var _answers: [Int: Result<TourStats, Error>] = [:]
    private var _fallback: TourStats
    private var _refreshes = 0
    private var _refreshed = 0
    private var _refreshResult: Result<ValuesRefreshInfo, Error> = .success(FakeStatsCore.nothing)
    private var held: [Int: DispatchSemaphore] = [:]
    private var heldRefreshes: [Int: DispatchSemaphore] = [:]

    static let nothing = ValuesRefreshInfo(recomputed: 0, upgraded: 0, terrain: 0, waiting: 0, failed: 0)

    init(_ fallback: TourStats) { _fallback = fallback }

    /// What every call answers that has no answer of its own.
    var fallback: TourStats {
        get { lock.withLock { _fallback } }
        set { lock.withLock { _fallback = newValue } }
    }
    var refreshResult: Result<ValuesRefreshInfo, Error> {
        get { lock.withLock { _refreshResult } }
        set { lock.withLock { _refreshResult = newValue } }
    }
    var queries: [StatsQuery] { lock.withLock { _queries } }
    /// Calls of `statistics` that returned.
    var answered: Int { lock.withLock { _answered } }
    var refreshes: Int { lock.withLock { _refreshes } }
    /// Calls of `refresh` that returned.
    var refreshed: Int { lock.withLock { _refreshed } }

    func answer(_ call: Int, _ result: Result<TourStats, Error>) { lock.withLock { _answers[call] = result } }
    func hold(_ call: Int) { lock.withLock { held[call] = DispatchSemaphore(value: 0) } }
    func release(_ call: Int) { lock.withLock { held[call] }?.signal() }
    func holdRefresh(_ call: Int) { lock.withLock { heldRefreshes[call] = DispatchSemaphore(value: 0) } }
    func releaseRefresh(_ call: Int) { lock.withLock { heldRefreshes[call] }?.signal() }

    func statistics(_ query: StatsQuery) throws -> TourStats {
        let (gate, result): (DispatchSemaphore?, Result<TourStats, Error>) = lock.withLock {
            let call = _queries.count
            _queries.append(query)
            return (held[call], _answers[call] ?? .success(_fallback))
        }
        gate?.wait()
        lock.withLock { _answered += 1 }
        return try result.get()
    }

    func refresh() throws -> ValuesRefreshInfo {
        let (gate, result) = lock.withLock {
            let call = _refreshes
            _refreshes += 1
            return (heldRefreshes[call], _refreshResult)
        }
        gate?.wait()
        lock.withLock { _refreshed += 1 }
        return try result.get()
    }
}

@MainActor
final class StatsControllerTests: XCTestCase {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }()

    private var now: Date { calendar.date(from: DateComponents(year: 2026, month: 6, day: 15, hour: 12))! }

    private func ms(_ year: Int, _ month: Int, _ day: Int) -> Int64 {
        Int64((calendar.date(from: DateComponents(year: year, month: month, day: day))!
            .timeIntervalSince1970 * 1000).rounded())
    }

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    /// Time for an answer that came back to reach the controller, which must ignore it.
    private func settle() async {
        try? await Task.sleep(nanoseconds: 100_000_000)
    }

    /// Statistics told apart by their number of tours.
    private func stats(_ tag: UInt32, firstYear: Int? = 2024, waiting: UInt32 = 0) -> TourStats {
        TourStats(
            sums: StatsSums(
                distanceM: 0, ascentM: 0, descentM: 0, movingS: 0, pauseS: 0, tours: tag, energyKcal: nil,
                energyMissing: 0),
            previous: nil, sports: [], bars: [], records: [], milestones: [], waiting: waiting,
            firstTourMs: firstYear.map { ms($0, 3, 1) }, body: false)
    }

    private func controller(_ core: FakeStatsCore, bodyChanges: PassthroughSubject<Void, Never>? = nil)
        -> StatsController
    {
        let date = now
        return StatsController(
            statistics: { try core.statistics($0) }, refresh: { try core.refresh() },
            bodyChanges: (bodyChanges ?? PassthroughSubject<Void, Never>()).eraseToAnyPublisher(), now: { date },
            calendar: calendar)
    }

    private func query(_ period: StatsPeriod, _ metric: StatsMetric = .time, firstYear: Int? = 2024) -> StatsQuery {
        StatsPeriods.query(period, metric: metric, now: now, firstYear: firstYear, calendar: calendar)
    }

    // MARK: The plain parts

    func testLoadNumbers() {
        var loads = StatsLoadNumbers()
        let first = loads.next()
        let second = loads.next()
        XCTAssertFalse(loads.isLatest(first))
        XCTAssertTrue(loads.isLatest(second))
        loads.voidAll()
        XCTAssertFalse(loads.isLatest(second))
        let third = loads.next()
        XCTAssertTrue(loads.isLatest(third))
    }

    func testRefreshGate() {
        var gate = StatsRefreshGate()
        XCTAssertTrue(gate.request())
        XCTAssertFalse(gate.request())
        XCTAssertFalse(gate.request())
        XCTAssertTrue(gate.running)
        // The requests meanwhile ask for exactly one more pass.
        XCTAssertTrue(gate.finished())
        XCTAssertTrue(gate.running)
        XCTAssertFalse(gate.finished())
        XCTAssertFalse(gate.running)
        XCTAssertTrue(gate.request())
    }

    // MARK: Loading

    func testLoadsOnAppear() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        XCTAssertEqual(stats.period, .year(2026))
        XCTAssertEqual(stats.metric, .time)
        stats.choose(.weeks)
        XCTAssertTrue(core.queries.isEmpty, "a closed page asks nothing")
        stats.choose(.year(2026))
        stats.appeared()
        XCTAssertTrue(stats.loading)
        await wait("shown") { stats.shown != nil }
        XCTAssertEqual(core.queries, [query(.year(2026), firstYear: nil)])
        XCTAssertEqual(stats.shownPeriod, .year(2026))
        XCTAssertEqual(stats.shown?.sums.tours, 1)
        XCTAssertFalse(stats.loading)
        XCTAssertNil(stats.failure)
        XCTAssertEqual(stats.barLabels, StatsTexts.months)
    }

    func testBodyChangeWhileShownLoadsAgain() async {
        let core = FakeStatsCore(stats(1))
        let body = PassthroughSubject<Void, Never>()
        let stats = controller(core, bodyChanges: body)
        body.send()
        XCTAssertTrue(core.queries.isEmpty, "a closed page asks nothing")
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        XCTAssertEqual(core.queries.count, 1)
        body.send()
        await wait("asked again") { core.answered == 2 && !stats.loading }
        XCTAssertEqual(core.queries.count, 2)
    }

    func testChoosingAPeriodLoadsIt() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.choose(.weeks)
        await wait("weeks") { stats.shownPeriod == .weeks }
        XCTAssertEqual(core.queries.last, query(.weeks))
        XCTAssertEqual(stats.barLabels.count, StatsPeriods.weeksDays)
        stats.choose(.year(2025))
        await wait("2025") { stats.shownPeriod == .year(2025) }
        XCTAssertEqual(core.queries.last, query(.year(2025)))
        XCTAssertEqual(core.queries.count, 3)
    }

    func testChoosingAMetricLoadsAgain() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.choose(.distance)
        XCTAssertEqual(stats.metric, .distance)
        await wait("asked again") { core.answered == 2 && !stats.loading }
        XCTAssertEqual(core.queries.last, query(.year(2026), .distance))
    }

    func testStepMovesWithinTheYearsOfTheTours() async {
        let core = FakeStatsCore(stats(1, firstYear: 2025))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.step(1)
        XCTAssertEqual(stats.period, .year(2026), "no year after the current one")
        stats.step(-1)
        XCTAssertEqual(stats.period, .year(2025))
        await wait("2025") { stats.shownPeriod == .year(2025) }
        stats.step(-1)
        XCTAssertEqual(stats.period, .year(2025), "no year before the first tour")
        stats.choose(.weeks)
        stats.step(-1)
        XCTAssertEqual(stats.period, .weeks, "only a year steps")
    }

    func testALateAnswerDoesNotReplaceANewerOne() async {
        let core = FakeStatsCore(stats(1))
        core.hold(0)
        core.answer(1, .success(stats(2)))
        let stats = controller(core)
        stats.appeared()
        await wait("first asked") { core.queries.count == 1 }
        stats.choose(.weeks)
        await wait("second shown") { stats.shownPeriod == .weeks }
        XCTAssertEqual(stats.shown?.sums.tours, 2)
        core.release(0)
        await wait("first answered") { core.answered == 2 }
        await settle()
        XCTAssertEqual(stats.shownPeriod, .weeks)
        XCTAssertEqual(stats.shown?.sums.tours, 2)
        XCTAssertFalse(stats.loading)
    }

    func testAFailureShowsNoOldNumbers() async {
        let core = FakeStatsCore(stats(1))
        core.answer(1, .failure(CoreError.Failed(code: "stats_failed", message: "kaputt")))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.choose(.weeks)
        await wait("failed") { stats.failure != nil }
        XCTAssertEqual(stats.failure, "kaputt")
        XCTAssertNil(stats.shown)
        XCTAssertNil(stats.shownPeriod)
        XCTAssertFalse(stats.loading)
        // Trying again clears the message.
        stats.appeared()
        await wait("shown again") { stats.shown != nil }
        XCTAssertNil(stats.failure)
        XCTAssertEqual(stats.shownPeriod, .weeks)
    }

    func testResetForgetsEverything() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.choose(.distance)
        await wait("distance") { core.answered == 2 && !stats.loading }
        core.hold(2)
        stats.choose(.weeks)
        await wait("weeks asked") { core.queries.count == 3 }
        stats.disappeared()
        stats.reset()
        XCTAssertNil(stats.shown)
        XCTAssertNil(stats.shownPeriod)
        XCTAssertNil(stats.failure)
        XCTAssertFalse(stats.loading)
        XCTAssertEqual(stats.period, .year(2026))
        XCTAssertEqual(stats.metric, .time)
        XCTAssertEqual(stats.barLabels, [])
        // The load of the previous account comes back and sets nothing.
        core.release(2)
        await wait("weeks answered") { core.answered == 3 }
        await settle()
        XCTAssertNil(stats.shown)
        XCTAssertNil(stats.shownPeriod)
        XCTAssertFalse(stats.loading)
        XCTAssertEqual(core.queries.count, 3, "a closed page asks nothing")
    }

    func testResetAfterTheEnergyMetricStartsWithTheTime() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.choose(.energy)
        XCTAssertEqual(stats.metric, .energy)
        await wait("energy") { core.answered == 2 && !stats.loading }
        XCTAssertEqual(core.queries.last, query(.year(2026), .energy))
        XCTAssertEqual(core.queries.last?.metric, "energy")
        stats.disappeared()
        // Another account: nothing of the energy of the previous one stays, the measure is the time again.
        stats.reset()
        XCTAssertEqual(stats.metric, .time)
        XCTAssertNil(stats.shown)
        XCTAssertNil(stats.shownPeriod)
        stats.appeared()
        await wait("new account shown") { stats.shown != nil }
        XCTAssertEqual(core.queries.last?.metric, "time")
    }

    func testResetOnAnOpenPageShowsOnlyTheNewAccount() async {
        let core = FakeStatsCore(stats(1))
        core.hold(0)
        core.answer(1, .success(stats(2)))
        let stats = controller(core)
        stats.choose(.weeks)
        stats.appeared()
        await wait("asked") { core.queries.count == 1 }
        stats.reset()
        await wait("new account shown") { stats.shown != nil }
        XCTAssertEqual(stats.shown?.sums.tours, 2)
        XCTAssertEqual(stats.shownPeriod, .year(2026))
        XCTAssertEqual(core.queries.last, query(.year(2026), firstYear: nil))
        core.release(0)
        await wait("old answered") { core.answered == 2 }
        await settle()
        XCTAssertEqual(stats.shown?.sums.tours, 2)
        XCTAssertEqual(stats.shownPeriod, .year(2026))
    }

    func testAllAsksAgainWithTheFirstYear() async {
        let core = FakeStatsCore(stats(1, firstYear: 2023))
        core.answer(1, .success(stats(2, firstYear: 2023)))
        let stats = controller(core)
        stats.choose(.all)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        XCTAssertEqual(core.queries, [query(.all, firstYear: nil), query(.all, firstYear: 2023)])
        XCTAssertEqual(core.queries.first?.bars.count, 1)
        XCTAssertEqual(core.queries.last?.bars.count, 4)
        // The answer with too few bars never shows.
        XCTAssertEqual(stats.shown?.sums.tours, 2)
        XCTAssertEqual(stats.shownPeriod, .all)
        XCTAssertEqual(stats.barLabels, ["2023", "2024", "2025", "2026"])
        // Known now: one load is enough.
        stats.choose(.distance)
        await wait("distance") { core.answered == 3 && !stats.loading }
        XCTAssertEqual(core.queries.last, query(.all, .distance, firstYear: 2023))
    }

    func testAllWithoutEarlierToursAsksOnce() async {
        let core = FakeStatsCore(stats(1, firstYear: nil))
        let stats = controller(core)
        stats.choose(.all)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        await settle()
        XCTAssertEqual(core.queries.count, 1)
        XCTAssertEqual(stats.barLabels, ["2026"])
    }

    // MARK: Recomputing

    func testOnlyOneRefreshRunsAndOneFollows() async {
        let core = FakeStatsCore(stats(1))
        core.holdRefresh(0)
        let stats = controller(core)
        stats.valuesMayBeStale()
        await wait("first pass runs") { core.refreshes == 1 }
        stats.valuesMayBeStale()
        stats.valuesMayBeStale()
        stats.valuesMayBeStale()
        XCTAssertEqual(core.refreshes, 1)
        core.releaseRefresh(0)
        await wait("passes done") { core.refreshed == 2 && !stats.refreshing }
        await settle()
        XCTAssertEqual(core.refreshes, 2)
        XCTAssertTrue(core.queries.isEmpty, "a closed page asks nothing")
    }

    func testARefreshThatChangedSomethingReloadsTheOpenPage() async {
        let core = FakeStatsCore(stats(1))
        core.refreshResult = .success(ValuesRefreshInfo(recomputed: 2, upgraded: 0, terrain: 0, waiting: 0, failed: 0))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        core.fallback = self.stats(2)
        stats.valuesMayBeStale()
        await wait("reloaded") { stats.shown?.sums.tours == 2 }
        XCTAssertEqual(core.queries.count, 2)
        // Terrain only counts too.
        core.refreshResult = .success(ValuesRefreshInfo(recomputed: 0, upgraded: 0, terrain: 1, waiting: 0, failed: 0))
        stats.valuesMayBeStale()
        await wait("reloaded again") { core.queries.count == 3 }
        // A closed page does not load.
        await wait("idle") { !stats.refreshing && !stats.loading }
        stats.disappeared()
        stats.valuesMayBeStale()
        await wait("pass done") { core.refreshed == 3 && !stats.refreshing }
        await settle()
        XCTAssertEqual(core.queries.count, 3)
        XCTAssertEqual(core.refreshes, 3)
    }

    /// A pass that gave tours new values, building blocks included, tells the tours (the energy of an open
    /// one may be another); one that changed nothing does not.
    func testAPassWithNewValuesTellsTheTours() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        var told = 0
        stats.onValuesChanged = {
            XCTAssertTrue(Thread.isMainThread)
            told += 1
        }
        stats.valuesMayBeStale()
        await wait("pass done") { core.refreshed == 1 && !stats.refreshing }
        await settle()
        XCTAssertEqual(told, 0)
        core.refreshResult = .success(ValuesRefreshInfo(recomputed: 0, upgraded: 1, terrain: 0, waiting: 0, failed: 0))
        stats.valuesMayBeStale()
        await wait("told") { told == 1 }
        core.refreshResult = .success(ValuesRefreshInfo(recomputed: 1, upgraded: 0, terrain: 0, waiting: 0, failed: 0))
        stats.valuesMayBeStale()
        await wait("told again") { told == 2 }
        await wait("idle") { !stats.refreshing }
        XCTAssertEqual(core.refreshes, 3, "no pass of its own")
    }

    /// A pass that fails may have given the tours before the failing one new values: it tells the tours too.
    func testAFailedPassTellsTheTours() async {
        let core = FakeStatsCore(stats(1))
        core.refreshResult = .failure(CoreError.Failed(code: "x", message: "kaputt"))
        let stats = controller(core)
        var told = 0
        stats.onValuesChanged = {
            XCTAssertTrue(Thread.isMainThread)
            told += 1
        }
        stats.valuesMayBeStale()
        await wait("told") { told == 1 }
        await wait("idle") { !stats.refreshing }
        XCTAssertEqual(core.refreshes, 1, "no pass of its own")
        XCTAssertNil(stats.failure)
    }

    func testARefreshThatChangedNothingDoesNot() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.valuesMayBeStale()
        await wait("pass done") { core.refreshed == 1 && !stats.refreshing }
        await settle()
        XCTAssertEqual(core.queries.count, 1)
        XCTAssertEqual(core.refreshes, 1, "no pass follows")
    }

    func testARefreshReloadsAPageThatWaitedForValues() async {
        let core = FakeStatsCore(stats(1, waiting: 3))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        core.fallback = self.stats(2)
        stats.valuesMayBeStale()
        await wait("reloaded") { stats.shown?.sums.tours == 2 }
        XCTAssertEqual(core.queries.count, 2)
    }

    /// A sync round brought or deleted tours: the open page loads again, without a pass.
    func testToursChangedReloadsTheOpenPage() async {
        let core = FakeStatsCore(stats(1))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        core.fallback = self.stats(2)
        stats.toursChanged()
        await wait("reloaded") { stats.shown?.sums.tours == 2 }
        XCTAssertEqual(core.queries.count, 2)
        XCTAssertEqual(core.refreshes, 0, "no recompute pass")
        // A closed page does not load.
        stats.disappeared()
        stats.toursChanged()
        await settle()
        XCTAssertEqual(core.queries.count, 2)
    }

    func testARefreshFailureShowsNothing() async {
        let core = FakeStatsCore(stats(1))
        core.refreshResult = .failure(CoreError.Failed(code: "x", message: "kaputt"))
        let stats = controller(core)
        stats.appeared()
        await wait("shown") { stats.shown != nil }
        stats.valuesMayBeStale()
        await wait("pass done") { core.refreshed == 1 && !stats.refreshing }
        await settle()
        XCTAssertNil(stats.failure)
        XCTAssertEqual(stats.shown?.sums.tours, 1)
        XCTAssertEqual(core.queries.count, 1)
        // The gate is open again.
        stats.valuesMayBeStale()
        await wait("second pass") { core.refreshed == 2 && !stats.refreshing }
    }
}
