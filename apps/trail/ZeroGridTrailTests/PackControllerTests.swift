import XCTest
@testable import ZeroGridTrail

/// A stand-in for the core's packing calls. Every call, of whatever kind, gets
/// the next index from 0 and is logged; a held call waits for `release` on its
/// own thread, so that the test decides when it answers. A call answers the
/// failure set for its index, else a value that names its index: a list has
/// `packed` = index, an overview one piece of gear named "call <index>".
private final class FakePackCore: @unchecked Sendable {
    private let lock = NSLock()
    private var _log: [String] = []
    private var _answered = 0
    private var failures: [Int: Error] = [:]
    private var held: [Int: DispatchSemaphore] = [:]

    /// What was asked, in the order the calls started.
    var log: [String] { lock.withLock { _log } }
    /// Calls that returned (or threw).
    var answered: Int { lock.withLock { _answered } }

    func fail(_ call: Int, _ code: String, _ message: String = "kaputt") {
        lock.withLock { failures[call] = CoreError.Failed(code: code, message: message) }
    }
    func hold(_ call: Int) { lock.withLock { held[call] = DispatchSemaphore(value: 0) } }
    func release(_ call: Int) { lock.withLock { held[call] }?.signal() }

    /// Logs the call, waits if it is held, and gives its index or throws its failure.
    private func call(_ what: String) throws -> Int {
        let (index, gate, failure): (Int, DispatchSemaphore?, Error?) = lock.withLock {
            let index = _log.count
            _log.append(what)
            return (index, held[index], failures[index])
        }
        gate?.wait()
        lock.withLock { _answered += 1 }
        if let failure { throw failure }
        return index
    }

    static func list(_ route: String, _ tag: Int) -> PackListInfo {
        PackListInfo(
            routeId: route, routeName: "Route \(route)", exists: true, hasModules: true, length: "day", sports: [],
            modules: [], groups: [], removed: [],
            weight: PackWeight(totalG: 0, packG: 0, missing: [], gearCount: 0), packed: UInt32(tag), total: 99)
    }

    private func listCall(_ what: String, _ route: String) throws -> PackListInfo {
        FakePackCore.list(route, try call(what))
    }

    var calls: PackCalls {
        PackCalls(
            overview: {
                let tag = try self.call("overview")
                return PackOverviewInfo(
                    gear: [PackGear(id: "g", name: "call \(tag)", category: "other", weightG: nil, worn: false, modules: 0)],
                    modules: [])
            },
            lists: {
                let tag = try self.call("lists")
                return [PackListSummaryInfo(routeId: "r", routeName: "call \(tag)", packed: 0, total: 0)]
            },
            list: { try self.listCall("list \($0)", $0) },
            addGear: { _ in "gear-\(try self.call("addGear"))" },
            updateGear: { id, _ in _ = try self.call("updateGear \(id)") },
            deleteGear: { _ = try self.call("deleteGear \($0)") },
            addModule: { _ in "module-\(try self.call("addModule"))" },
            updateModule: { id, _ in _ = try self.call("updateModule \(id)") },
            deleteModule: { _ = try self.call("deleteModule \($0)") },
            setLength: { try self.listCall("setLength \($0) \($1)", $0) },
            setSport: { try self.listCall("setSport \($0) \($1) \($2)", $0) },
            setModule: { try self.listCall("setModule \($0) \($1) \($2)", $0) },
            setChecked: { try self.listCall("setChecked \($0) \($1) \($2)", $0) },
            resetChecks: { try self.listCall("resetChecks \($0)", $0) },
            removeItem: { try self.listCall("removeItem \($0) \($1)", $0) },
            restoreItem: { try self.listCall("restoreItem \($0) \($1)", $0) },
            addItem: { try self.listCall("addItem \($0) \($1) \($2)", $0) },
            deleteList: { try self.listCall("deleteList \($0)", $0) })
    }
}

@MainActor
final class PackControllerTests: XCTestCase {
    private let gear = PackGearInput(name: "Schlauch", category: "tools", weightG: 120, worn: false)
    private let module = PackModuleInput(
        name: "MTB", sports: ["mtb"], duration: "any", minEleM: nil, manualOnly: false, items: [])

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

    private func controller(_ core: FakePackCore) -> PackController {
        PackController(calls: core.calls)
    }

    /// A controller with the list of route "r1" open and shown (call 0).
    private func opened(_ core: FakePackCore) async -> PackController {
        let pack = controller(core)
        pack.open(route: "r1", name: "Runde")
        await wait("list shown") { pack.list != nil }
        return pack
    }

    // MARK: Reading

    func testWhereAClosedListLeads() {
        XCTAssertEqual(PackPresenter.after(closing: .list, fromLists: true, reason: nil), .lists)
        XCTAssertNil(PackPresenter.after(closing: .list, fromLists: false, reason: nil), "opened at a route")
        XCTAssertNil(PackPresenter.after(closing: .list, fromLists: true, reason: .routeGone))
        XCTAssertNil(PackPresenter.after(closing: .list, fromLists: true, reason: .accountChanged))
        XCTAssertNil(PackPresenter.after(closing: .gear, fromLists: true, reason: nil))
    }

    func testAReasonToCloseCountsDuringTheHopToTheList() {
        XCTAssertTrue(PackPresenter.closesList(page: .list, next: nil))
        XCTAssertTrue(PackPresenter.closesList(page: nil, next: .list), "between Packlisten and the list")
        XCTAssertFalse(PackPresenter.closesList(page: .lists, next: nil))
        XCTAssertFalse(PackPresenter.closesList(page: nil, next: nil))
    }

    func testAppearReadsOverviewAndLists() async {
        let core = FakePackCore()
        let pack = controller(core)
        XCTAssertNil(pack.overview)
        XCTAssertTrue(pack.lists.isEmpty)
        pack.appeared()
        XCTAssertTrue(pack.loading)
        await wait("overview") { pack.overview != nil && !pack.loading }
        XCTAssertEqual(core.log, ["overview", "lists"])
        XCTAssertEqual(pack.overview?.gear.first?.name, "call 0")
        XCTAssertEqual(pack.lists.first?.routeName, "call 1")
        XCTAssertNil(pack.message)
    }

    func testOpenShowsTheListAndItsName() async {
        let core = FakePackCore()
        core.hold(0)
        let pack = controller(core)
        pack.open(route: "r1", name: "Runde")
        XCTAssertEqual(pack.openRoute?.id, "r1")
        XCTAssertEqual(pack.openRoute?.name, "Runde")
        XCTAssertTrue(pack.loading)
        core.release(0)
        await wait("shown") { pack.list != nil }
        XCTAssertEqual(core.log, ["list r1"])
        XCTAssertEqual(pack.list?.packed, 0)
        XCTAssertEqual(pack.openRoute?.name, "Route r1", "the name of the core's answer")
        XCTAssertFalse(pack.loading)
        XCTAssertFalse(pack.unreadable)
        XCTAssertNil(pack.closed)
        pack.closeList()
        XCTAssertNil(pack.openRoute)
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.closed, "closed by the user: no reason")
    }

    // MARK: Writing the list

    /// Many quick ticks: each runs after the one before has ended, all in the
    /// order asked; no answer but the last asked is drawn, so nothing jumps back.
    func testTenQuickChecksRunInOrderAndOnlyTheLastShows() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.hold(1)
        core.hold(10)
        for n in 0..<10 { pack.setChecked("g\(n)", checked: n % 2 == 0) }
        await wait("first started") { core.log.count == 2 }
        await settle()
        XCTAssertEqual(core.log.count, 2, "a step starts only when the one before it ended")
        core.release(1)
        await wait("nine answered") { core.answered == 10 }
        await settle()
        XCTAssertEqual(pack.list?.packed, 0, "answers a later step replaces are not drawn")
        core.release(10)
        await wait("last shown") { pack.list?.packed == 10 }
        XCTAssertEqual(
            Array(core.log.dropFirst()), (0..<10).map { "setChecked r1 g\($0) \($0 % 2 == 0)" })
        await settle()
        XCTAssertEqual(core.log.count, 11, "no read after steps that all worked")
        XCTAssertNil(pack.message)
    }

    func testASuccessfulStepThenAFailedOneShowsTheListReadAgain() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.hold(1)
        core.fail(2, "storage_x", "kaputt")
        pack.setSport("mtb", on: true)
        pack.setLength("multi_day")
        await wait("both asked") { core.log.count == 2 }
        core.release(1)
        await wait("read again") { pack.list?.packed == 3 }
        XCTAssertEqual(core.log, ["list r1", "setSport r1 mtb true", "setLength r1 multi_day", "list r1"])
        XCTAssertEqual(pack.message, "kaputt")
        await settle()
        XCTAssertEqual(core.log.count, 4, "read once")
        pack.clearMessage()
        XCTAssertNil(pack.message)
    }

    func testAFailedReadIsNotReadAgain() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.fail(1, "storage_x", "kaputt")
        pack.packChanged()
        await wait("message") { pack.message != nil }
        await settle()
        XCTAssertEqual(core.log, ["list r1", "list r1"])
        XCTAssertEqual(pack.list?.packed, 0)
        XCTAssertNil(pack.closed)
    }

    func testNotFoundOnAWriteReadsAgainSilently() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.fail(1, "not_found")
        pack.removeItem("g1")
        await wait("read again") { pack.list?.packed == 4 }
        // The gear may be gone: the overview is read too.
        XCTAssertEqual(core.log, ["list r1", "removeItem r1 g1", "overview", "lists", "list r1"])
        XCTAssertNil(pack.message)
        XCTAssertNil(pack.closed)
        XCTAssertEqual(pack.openRoute?.id, "r1")
    }

    func testNotFoundOnAReadClosesThePageOnce() async {
        let core = FakePackCore()
        core.fail(0, "not_found")
        let pack = controller(core)
        pack.open(route: "r1", name: "Runde")
        await wait("closed") { pack.closed != nil }
        XCTAssertEqual(pack.closed, .routeGone)
        XCTAssertNil(pack.openRoute)
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.message, "no error dialog")
        XCTAssertFalse(pack.loading)
        await settle()
        XCTAssertEqual(core.log, ["list r1"], "no loop")
        // Opening again starts over.
        pack.open(route: "r2", name: "Andere")
        XCTAssertNil(pack.closed)
        await wait("shown") { pack.list != nil }
    }

    func testTheOpenRouteGoneInARoundClosesThePage() async {
        let core = FakePackCore()
        let pack = await opened(core)
        pack.routesChanged(["r9"])
        await settle()
        XCTAssertEqual(core.log, ["list r1"], "another route: nothing to read")
        core.fail(1, "not_found")
        pack.routesChanged(["r9", "r1"])
        await wait("closed") { pack.closed == .routeGone }
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.message)
    }

    func testAnUnreadableListOffersOnlyToBeRemoved() async {
        let core = FakePackCore()
        core.fail(0, "pack_list_unreadable")
        let pack = controller(core)
        pack.open(route: "r1", name: "Runde")
        await wait("unreadable") { pack.unreadable }
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.message)
        XCTAssertNil(pack.closed)
        XCTAssertEqual(pack.openRoute?.id, "r1")
        XCTAssertFalse(pack.loading)
        await settle()
        XCTAssertEqual(core.log, ["list r1"])
        pack.deleteList()
        await wait("fresh list") { pack.list != nil }
        XCTAssertFalse(pack.unreadable)
        XCTAssertEqual(core.log.last, "deleteList r1")
    }

    func testAWriteThatFindsTheListUnreadableShowsThat() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.fail(1, "pack_list_unreadable")
        pack.setModule("m1", on: false)
        await wait("unreadable") { pack.unreadable }
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.message)
        await settle()
        XCTAssertEqual(core.log, ["list r1", "setModule r1 m1 false"])
    }

    func testAddItemWithARejectedCount() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.fail(1, "pack_count")
        let saved = await pack.addItem(gear: "g1", count: 0)
        XCTAssertEqual(saved, .field(.count, "Die Anzahl muss zwischen 1 und 99 liegen."))
        XCTAssertNil(pack.message, "the field shows it")
        await wait("read again") { pack.list?.packed == 2 }
        XCTAssertEqual(core.log, ["list r1", "addItem r1 g1 0", "list r1"])
        let added = await pack.addItem(gear: "g1", count: 2)
        XCTAssertEqual(added, .done("g1"))
        await wait("added shown") { pack.list?.packed == 3 }
    }

    func testAddItemOfGearGoneElsewhere() async {
        let core = FakePackCore()
        let pack = await opened(core)
        core.fail(1, "not_found")
        let saved = await pack.addItem(gear: "g1", count: 1)
        XCTAssertEqual(saved, .gone)
        XCTAssertNil(pack.message)
        await wait("read again") { pack.list?.packed == 4 }
        XCTAssertEqual(core.log, ["list r1", "addItem r1 g1 1", "overview", "lists", "list r1"])
    }

    func testOpeningASecondRouteDropsAnswersOfTheFirst() async {
        let core = FakePackCore()
        core.hold(0)
        core.fail(0, "not_found")
        let pack = controller(core)
        pack.open(route: "r1", name: "Eins")
        await wait("first asked") { core.log.count == 1 }
        pack.open(route: "r2", name: "Zwei")
        XCTAssertEqual(pack.openRoute?.id, "r2")
        XCTAssertNil(pack.list)
        core.release(0)
        await wait("second shown") { pack.list != nil }
        XCTAssertEqual(pack.list?.routeId, "r2")
        XCTAssertNil(pack.closed, "the first route's answer closes nothing")
        XCTAssertEqual(pack.openRoute?.id, "r2")
        // A write of the first route still under way is dropped too.
        core.hold(2)
        pack.setChecked("g1", checked: true)
        await wait("write asked") { core.log.count == 3 }
        pack.open(route: "r3", name: "Drei")
        core.release(2)
        await wait("third shown") { pack.list?.routeId == "r3" }
        await settle()
        XCTAssertEqual(pack.list?.routeId, "r3")
        XCTAssertEqual(pack.list?.packed, 3)
    }

    // MARK: Gear and modules

    func testInputErrorsComeBackAtTheirFieldWithoutAMessage() async {
        let core = FakePackCore()
        let pack = controller(core)
        core.fail(0, "pack_weight")
        let gearSaved = await pack.save(gear: gear, id: nil)
        XCTAssertEqual(gearSaved, .field(.weight, "Das Gewicht muss zwischen 1 g und 100 kg liegen."))
        core.fail(1, "pack_too_many")
        let moduleSaved = await pack.save(module: module, id: "m1")
        XCTAssertEqual(moduleSaved, .field(.items, "Ein Modul fasst höchstens 1000 Gegenstände."))
        XCTAssertNil(pack.message)
        await settle()
        XCTAssertEqual(core.log, ["addGear", "updateModule m1"], "nothing read after a rejected input")
    }

    func testASavedEntryReadsTheOverviewAgain() async {
        let core = FakePackCore()
        let pack = controller(core)
        let saved = await pack.save(gear: gear, id: nil)
        XCTAssertEqual(saved, .done("gear-0"))
        await wait("overview") { pack.overview != nil }
        let updated = await pack.save(gear: gear, id: "g7")
        XCTAssertEqual(updated, .done("g7"))
        let module = await pack.save(module: module, id: nil)
        XCTAssertEqual(module, .done("module-6"))
        XCTAssertEqual(
            Array(core.log.prefix(7)),
            ["addGear", "overview", "lists", "updateGear g7", "overview", "lists", "addModule"])
        XCTAssertNil(pack.message)
    }

    func testAnEntryGoneElsewhereClosesItsFormWithAHint() async {
        let core = FakePackCore()
        let pack = controller(core)
        core.fail(0, "not_found")
        let gearSaved = await pack.save(gear: gear, id: "g1")
        XCTAssertEqual(gearSaved, .gone)
        XCTAssertEqual(pack.message, PackTexts.gearDeletedElsewhere)
        await wait("overview read") { pack.overview != nil }
        pack.clearMessage()
        core.fail(3, "not_found")
        let moduleSaved = await pack.save(module: module, id: "m1")
        XCTAssertEqual(moduleSaved, .gone)
        XCTAssertEqual(pack.message, PackTexts.moduleDeletedElsewhere)
    }

    func testAnyOtherFailureOfASaveGoesToTheMessage() async {
        let core = FakePackCore()
        let pack = controller(core)
        core.fail(0, "storage", "disk")
        let saved = await pack.save(gear: gear, id: nil)
        XCTAssertEqual(saved, .failed)
        XCTAssertEqual(pack.message, "Datenbankfehler")
    }

    func testDeletingReadsAgain() async {
        let core = FakePackCore()
        let pack = await opened(core)
        let deleted = await pack.deleteGear("g1")
        XCTAssertTrue(deleted)
        await wait("read again") { core.log.count == 5 }
        XCTAssertEqual(core.log, ["list r1", "deleteGear g1", "overview", "lists", "list r1"])
        core.fail(5, "storage", "disk")
        let failed = await pack.deleteModule("m1")
        XCTAssertFalse(failed)
        XCTAssertEqual(pack.message, "Datenbankfehler")
    }

    // MARK: Sync and account

    func testPackChangedReadsTheOverviewAndTheListOnlyIfOneIsOpen() async {
        let core = FakePackCore()
        let pack = controller(core)
        pack.packChanged()
        await settle()
        XCTAssertEqual(core.log, [], "nothing shown yet: nothing to read")
        pack.appeared()
        await wait("overview") { pack.overview != nil }
        pack.packChanged()
        await wait("read again") { pack.overview?.gear.first?.name == "call 2" }
        await settle()
        XCTAssertEqual(core.log, ["overview", "lists", "overview", "lists"], "no list is open")
        pack.open(route: "r1", name: "Runde")
        await wait("shown") { pack.list?.packed == 4 }
        pack.packChanged()
        await wait("list read again") { pack.list?.packed == 7 }
        await settle()
        XCTAssertEqual(core.log.count, 8)
        XCTAssertEqual(core.log.filter { $0 == "list r1" }.count, 2)
        pack.closeList()
        await settle()
        let count = core.log.count
        pack.packChanged()
        await settle()
        XCTAssertEqual(core.log.count, count + 2)
        XCTAssertFalse(core.log.suffix(2).contains("list r1"))
    }

    func testRoutesChangedReadsTheListsOfAnOpenTab() async {
        let core = FakePackCore()
        let pack = controller(core)
        pack.routesChanged(["r1"])
        pack.settled()
        await settle()
        XCTAssertEqual(core.log, [])
        pack.appeared()
        await wait("overview") { pack.overview != nil }
        pack.routesChanged(["r1"])
        await wait("lists read again") { pack.lists.first?.routeName == "call 3" }
        pack.settled()
        await wait("read after the round") { pack.lists.first?.routeName == "call 5" }
    }

    func testResetDropsALateAnswerAndEmptiesEverything() async {
        let core = FakePackCore()
        let pack = controller(core)
        pack.appeared()
        await wait("overview") { pack.overview != nil }
        pack.open(route: "r1", name: "Runde")
        await wait("shown") { pack.list != nil }
        core.fail(3, "storage", "disk")
        pack.setChecked("g1", checked: true)
        await wait("message") { pack.message != nil }
        await wait("read again") { core.log.count == 5 }
        await wait("idle") { core.answered == 5 }
        core.hold(5)
        core.hold(6)
        pack.setChecked("g2", checked: true)
        pack.disappeared()
        pack.refresh()
        await wait("asked") { core.log.count == 6 }
        pack.reset()
        XCTAssertNil(pack.overview)
        XCTAssertTrue(pack.lists.isEmpty)
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.openRoute)
        XCTAssertNil(pack.message)
        XCTAssertFalse(pack.unreadable)
        XCTAssertFalse(pack.loading)
        XCTAssertEqual(pack.closed, .accountChanged)
        core.release(5)
        core.release(6)
        await wait("late answers came") { core.answered == 8 }
        await settle()
        XCTAssertNil(pack.overview)
        XCTAssertTrue(pack.lists.isEmpty)
        XCTAssertNil(pack.list)
        XCTAssertNil(pack.openRoute)
        XCTAssertFalse(pack.loading)
        XCTAssertEqual(core.log.count, 8, "a hidden tab reads nothing after the change")
    }

    func testResetOnAnOpenTabShowsOnlyTheNewAccount() async {
        let core = FakePackCore()
        core.hold(0)
        let pack = controller(core)
        pack.appeared()
        await wait("asked") { core.log.count == 1 }
        pack.reset()
        XCTAssertNil(pack.closed, "no list was open")
        core.release(0)
        await wait("new account shown") { pack.overview != nil }
        XCTAssertEqual(pack.overview?.gear.first?.name, "call 2")
        await settle()
        XCTAssertEqual(pack.overview?.gear.first?.name, "call 2")
    }

    func testALateSaveOfThePreviousAccountChangesNothing() async {
        let core = FakePackCore()
        core.hold(0)
        let pack = controller(core)
        async let saved = pack.save(gear: gear, id: nil)
        await wait("asked") { core.log.count == 1 }
        pack.reset()
        core.release(0)
        let result = await saved
        XCTAssertEqual(result, .failed)
        XCTAssertNil(pack.message)
        await settle()
        XCTAssertEqual(core.log, ["addGear"], "nothing read for the previous account")
    }
}
