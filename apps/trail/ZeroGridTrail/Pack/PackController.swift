import Combine
import Foundation

/// The calls into the core that the packing pages use, replaceable in tests.
/// Each runs on the controller's queue, never on the main thread.
struct PackCalls {
    var overview: () throws -> PackOverviewInfo
    var lists: () throws -> [PackListSummaryInfo]
    /// route
    var list: (String) throws -> PackListInfo
    var addGear: (PackGearInput) throws -> String
    /// id, input
    var updateGear: (String, PackGearInput) throws -> Void
    var deleteGear: (String) throws -> Void
    var addModule: (PackModuleInput) throws -> String
    /// id, input
    var updateModule: (String, PackModuleInput) throws -> Void
    var deleteModule: (String) throws -> Void
    /// route, length
    var setLength: (String, String) throws -> PackListInfo
    /// route, sport, on
    var setSport: (String, String, Bool) throws -> PackListInfo
    /// route, module, on
    var setModule: (String, String, Bool) throws -> PackListInfo
    /// route, gear, checked
    var setChecked: (String, String, Bool) throws -> PackListInfo
    /// route
    var resetChecks: (String) throws -> PackListInfo
    /// route, gear
    var removeItem: (String, String) throws -> PackListInfo
    /// route, gear
    var restoreItem: (String, String) throws -> PackListInfo
    /// route, gear, count
    var addItem: (String, String, UInt32) throws -> PackListInfo
    /// route
    var deleteList: (String) throws -> PackListInfo
}

extension PackCalls {
    init(core: CoreApp) {
        self.init(
            overview: { try core.packOverview() },
            lists: { try core.packLists() },
            list: { try core.packList(route: $0) },
            addGear: { try core.packAddGear(input: $0) },
            updateGear: { try core.packUpdateGear(id: $0, input: $1) },
            deleteGear: { try core.packDeleteGear(id: $0) },
            addModule: { try core.packAddModule(input: $0) },
            updateModule: { try core.packUpdateModule(id: $0, input: $1) },
            deleteModule: { try core.packDeleteModule(id: $0) },
            setLength: { try core.packSetLength(route: $0, length: $1) },
            setSport: { try core.packSetSport(route: $0, sport: $1, on: $2) },
            setModule: { try core.packSetModule(route: $0, module: $1, on: $2) },
            setChecked: { try core.packSetChecked(route: $0, gear: $1, checked: $2) },
            resetChecks: { try core.packResetChecks(route: $0) },
            removeItem: { try core.packRemoveItem(route: $0, gear: $1) },
            restoreItem: { try core.packRestoreItem(route: $0, gear: $1) },
            addItem: { try core.packAddItem(route: $0, gear: $1, count: $2) },
            deleteList: { try core.packDeleteList(route: $0) })
    }
}

/// How a form's save (or adding to the packing list) ended.
enum PackSaved: Equatable {
    /// Stored; the id of the entry (of the gear, when adding to the list).
    case done(String)
    /// The core refused the input: the form shows the text at the field.
    case field(PackField, String)
    /// Failed. The text, if any, is in `message`; an answer for an older
    /// session or another account comes without one.
    case failed
    /// The entry was deleted elsewhere: the form closes; for gear and modules
    /// the hint is in `message`.
    case gone
}

/// Why the page of the packing list closed without the user closing it.
enum PackClosed: Equatable {
    /// The route is gone (deleted on another device and synced).
    case routeGone
    /// Another account is signed in; the page closes without a hint.
    case accountChanged
}

/// The state of the packing pages: gear, modules, the stored packing lists and
/// the one open list. The core computes everything; every write returns the
/// new view, which replaces what is shown. The core's calls run one after
/// another on a serial queue, never on the main thread. The writes of the open
/// list are steps: they run in the order asked, and only the answer of the
/// last step asked is shown (as `Steps` in Base, `apps/base/ui/src/gear-logic.ts`).
@MainActor
final class PackController: ObservableObject {
    @Published private(set) var overview: PackOverviewInfo?
    @Published private(set) var lists: [PackListSummaryInfo] = []
    /// The open packing list, nil until its first answer (and when unreadable).
    @Published private(set) var list: PackListInfo?
    /// The route whose packing list is open; its name as the core last told it.
    @Published private(set) var openRoute: (id: String, name: String)?
    /// The open list cannot be read (newer version or damaged): it can only be removed.
    @Published private(set) var unreadable = false
    /// The overview or the open list is being read.
    @Published private(set) var loading = false
    /// An error or a hint for the page in front; `clearMessage()` once shown.
    @Published private(set) var message: String?
    /// Why the page of the list closed; nil while open or closed by the user.
    @Published private(set) var closed: PackClosed?

    private let calls: PackCalls
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.pack", qos: .userInitiated)
    /// Changes with the account: an answer asked for before belongs to the previous one.
    private var account = 0
    /// Changes whenever another list opens or the open one closes: answers of steps
    /// asked before are not shown, and their failures do nothing.
    private var session = 0
    /// The number of the last step of the list asked; only its answer is shown.
    private var asked = 0
    /// The number of the last read of the overview; only its answer is shown.
    private var reads = 0
    private var readingOverview = false
    private var readingList = false
    /// The tab is on screen.
    private var visible = false

    init(calls: PackCalls) {
        self.calls = calls
    }

    convenience init(core: CoreApp) {
        self.init(calls: PackCalls(core: core))
    }

    // MARK: - Reading

    /// The tab opened: gear, modules and lists are read.
    func appeared() {
        visible = true
        readOverview()
    }

    func disappeared() {
        visible = false
    }

    /// Reads gear, modules and the stored lists again.
    func refresh() {
        readOverview()
    }

    /// Opens the packing list of `route`; `name` stands until the core's answer.
    /// The same route again reads it again.
    func open(route: String, name: String) {
        if openRoute?.id != route {
            session += 1
            openRoute = (route, name)
            list = nil
            unreadable = false
            message = nil
        }
        closed = nil
        readList()
    }

    /// The user closed the page of the list; the tab shows its new state.
    func closeList() {
        endSession(nil)
        if holdsOverview { readOverview() }
    }

    func clearMessage() {
        message = nil
    }

    /// A hint of a page for the line on top, such as a form that closed because
    /// its entry was deleted elsewhere.
    func showMessage(_ text: String) {
        message = text
    }

    // MARK: - Gear and modules

    /// Stores a new piece of gear (`id` nil) or replaces one.
    func save(gear: PackGearInput, id: String?) async -> PackSaved {
        let calls = calls
        return await store(gone: PackTexts.gearDeletedElsewhere) {
            if let id {
                try calls.updateGear(id, gear)
                return id
            }
            return try calls.addGear(gear)
        }
    }

    /// Stores a new module (`id` nil) or replaces one.
    func save(module: PackModuleInput, id: String?) async -> PackSaved {
        let calls = calls
        return await store(gone: PackTexts.moduleDeletedElsewhere) {
            if let id {
                try calls.updateModule(id, module)
                return id
            }
            return try calls.addModule(module)
        }
    }

    /// Deletes a piece of gear; whether it is gone (else the text is in `message`).
    @discardableResult
    func deleteGear(_ id: String) async -> Bool {
        let calls = calls
        return await delete { try calls.deleteGear(id) }
    }

    /// Deletes a module; whether it is gone (else the text is in `message`).
    @discardableResult
    func deleteModule(_ id: String) async -> Bool {
        let calls = calls
        return await delete { try calls.deleteModule(id) }
    }

    // MARK: - Writing the open list

    func setLength(_ length: String) {
        let calls = calls
        write { try calls.setLength($0, length) }
    }

    func setSport(_ sport: String, on: Bool) {
        let calls = calls
        write { try calls.setSport($0, sport, on) }
    }

    func setModule(_ module: String, on: Bool) {
        let calls = calls
        write { try calls.setModule($0, module, on) }
    }

    func setChecked(_ gear: String, checked: Bool) {
        let calls = calls
        write { try calls.setChecked($0, gear, checked) }
    }

    func resetChecks() {
        let calls = calls
        write { try calls.resetChecks($0) }
    }

    func removeItem(_ gear: String) {
        let calls = calls
        write { try calls.removeItem($0, gear) }
    }

    func restoreItem(_ gear: String) {
        let calls = calls
        write { try calls.restoreItem($0, gear) }
    }

    /// Removes the stored list, also an unreadable one; the page then shows the
    /// list the route has without it.
    func deleteList() {
        let calls = calls
        write { try calls.deleteList($0) }
    }

    /// Takes `count` pieces of `gear` along by hand. A refused count comes back
    /// as `.field(.count, …)` without a message; gear (or a route) gone comes
    /// back as `.gone`, silently, and the overview is read again.
    func addItem(gear: String, count: UInt32) async -> PackSaved {
        let calls = calls
        return await withCheckedContinuation { (done: CheckedContinuation<PackSaved, Never>) in
            write(fieldErrors: true) { try calls.addItem($0, gear, count) } ended: { result, current in
                switch result {
                case _ where !current: done.resume(returning: .failed)
                case .success: done.resume(returning: .done(gear))
                case .failure(let error):
                    if let field = PackTexts.fieldError(error) {
                        done.resume(returning: .field(field.field, field.text))
                    } else if Self.code(error) == "not_found" {
                        done.resume(returning: .gone)
                    } else {
                        done.resume(returning: .failed)
                    }
                }
            }
        }
    }

    // MARK: - Sync and account

    /// A sync round took gear, modules or packing lists: what is shown is read again.
    func packChanged() {
        if holdsOverview { readOverview() }
        if openRoute != nil { readList() }
    }

    /// A sync round took these routes: the open list may have other sports or be gone;
    /// the tab shows the names of the routes.
    func routesChanged(_ ids: [String]) {
        if holdsOverview { readOverview() }
        if let route = openRoute?.id, ids.contains(route) { readList() }
    }

    /// A sync round ended: the tab shows what it took.
    func settled() {
        if holdsOverview { readOverview() }
    }

    /// The account changed: nothing of the previous one shows, not even from a
    /// call that runs; an open list closes.
    func reset() {
        account += 1
        let wasOpen = openRoute != nil
        endSession(wasOpen ? .accountChanged : nil)
        overview = nil
        lists = []
        message = nil
        readingOverview = false
        updateLoading()
        if visible { readOverview() }
    }

    // MARK: - Overview

    /// Something of the overview is on screen or kept: it follows changes.
    private var holdsOverview: Bool { visible || overview != nil }

    private func readOverview() {
        reads += 1
        let number = reads
        let account = account
        let calls = calls
        readingOverview = true
        updateLoading()
        // Holds the controller only for the time of the call.
        queue.async {
            let overview = Result { try calls.overview() }
            let lists = Result { try calls.lists() }
            DispatchQueue.main.async {
                self.overviewRead(overview, lists, number: number, account: account)
            }
        }
    }

    private func overviewRead(
        _ overview: Result<PackOverviewInfo, Error>, _ lists: Result<[PackListSummaryInfo], Error>, number: Int,
        account: Int
    ) {
        guard account == self.account, number == reads else { return }
        readingOverview = false
        updateLoading()
        switch overview {
        case .success(let value): self.overview = value
        case .failure(let error): message = PackTexts.error(error)
        }
        switch lists {
        case .success(let value): self.lists = value
        case .failure(let error): message = PackTexts.error(error)
        }
    }

    /// Runs a write of gear or a module; after it the overview and an open list
    /// are read again.
    private func store(gone: String, _ work: @escaping () throws -> String) async -> PackSaved {
        let account = account
        let result = await run(work)
        guard account == self.account else { return .failed }
        switch result {
        case .success(let id):
            entriesChanged()
            return .done(id)
        case .failure(let error):
            if let field = PackTexts.fieldError(error) { return .field(field.field, field.text) }
            if Self.code(error) == "not_found" {
                message = gone
                entriesChanged()
                return .gone
            }
            message = PackTexts.error(error)
            return .failed
        }
    }

    private func delete(_ work: @escaping () throws -> Void) async -> Bool {
        let account = account
        let result = await run(work)
        guard account == self.account else { return false }
        switch result {
        case .success:
            entriesChanged()
            return true
        case .failure(let error):
            message = PackTexts.error(error)
            return false
        }
    }

    /// Gear or modules changed: the overview and the open list show it.
    private func entriesChanged() {
        readOverview()
        if openRoute != nil { readList() }
    }

    /// Runs `work` on the queue, after every call asked before it.
    private func run<T>(_ work: @escaping () throws -> T) async -> Result<T, Error> {
        let queue = queue
        return await withCheckedContinuation { (done: CheckedContinuation<Result<T, Error>, Never>) in
            queue.async { done.resume(returning: Result { try work() }) }
        }
    }

    // MARK: - Steps of the open list

    private func readList() {
        guard openRoute != nil else { return }
        readingList = true
        updateLoading()
        let calls = calls
        step(write: false) { try calls.list($0) }
    }

    private func write(
        fieldErrors: Bool = false, _ call: @escaping (String) throws -> PackListInfo,
        ended: ((Result<PackListInfo, Error>, Bool) -> Void)? = nil
    ) {
        step(write: true, fieldErrors: fieldErrors, call, ended: ended)
    }

    /// Asks a step of the open list. `ended` gets its result on the main thread,
    /// and whether the list it was asked for is still the open one.
    /// `fieldErrors`: the caller shows an input error at its field.
    private func step(
        write: Bool, fieldErrors: Bool = false, _ call: @escaping (String) throws -> PackListInfo,
        ended: ((Result<PackListInfo, Error>, Bool) -> Void)? = nil
    ) {
        guard let route = openRoute?.id else {
            ended?(.failure(CoreError.Failed(code: "not_found", message: "no list is open")), false)
            return
        }
        asked += 1
        let number = asked
        let session = session
        // Holds the controller only for the time of the call.
        queue.async {
            let result = Result { try call(route) }
            DispatchQueue.main.async {
                let current = session == self.session
                if current {
                    self.stepEnded(result, number: number, route: route, write: write, fieldErrors: fieldErrors)
                }
                ended?(result, current)
            }
        }
    }

    private func stepEnded(
        _ result: Result<PackListInfo, Error>, number: Int, route: String, write: Bool, fieldErrors: Bool
    ) {
        if number == asked {
            readingList = false
            updateLoading()
        }
        switch result {
        case .success(let info):
            // A later step will replace this answer: drawing it would jump back.
            guard number == asked, info.routeId == route else { return }
            list = info
            openRoute = (route, info.routeName)
            unreadable = false
        case .failure(let error):
            failed(error, write: write, shownByCaller: fieldErrors && PackTexts.fieldError(error) != nil)
        }
    }

    /// After a failed step, as `stepFailure` in Base: a read that finds no
    /// route closes the page; a write that finds nothing (route or gear) and an
    /// input error the caller shows read the list again without a message; an
    /// unreadable list shows that; any other error goes to `message`, after a
    /// write followed by one read. A read is never followed by another read,
    /// so a failing one cannot loop.
    private func failed(_ error: Error, write: Bool, shownByCaller: Bool) {
        let code = Self.code(error)
        if code == "pack_list_unreadable" {
            list = nil
            unreadable = true
            return
        }
        if !write {
            if code == "not_found" {
                endSession(.routeGone)
            } else {
                message = PackTexts.error(error)
            }
            return
        }
        if code == "not_found" {
            // The gear may be gone: what the pages offer is read again too.
            readOverview()
        } else if !shownByCaller {
            message = PackTexts.error(error)
        }
        // The answer of an earlier step may have been dropped for this one:
        // read what the core has now, once.
        readList()
    }

    /// Closes the open list: answers of its steps are dropped from now on.
    private func endSession(_ reason: PackClosed?) {
        session += 1
        openRoute = nil
        list = nil
        unreadable = false
        readingList = false
        updateLoading()
        closed = reason
    }

    private func updateLoading() {
        let now = readingOverview || readingList
        if loading != now { loading = now }
    }

    private static func code(_ error: Error) -> String? {
        guard case CoreError.Failed(let code, _) = error else { return nil }
        return code
    }
}
