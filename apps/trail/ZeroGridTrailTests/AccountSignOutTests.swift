import Combine
import XCTest
@testable import ZeroGridTrail

/// The question before signing out: what it warns about comes from what is not at the server yet.
@MainActor
final class AccountSignOutTests: XCTestCase {
    private final class NoTime: BackgroundTime {
        func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? { nil }
        func endBackgroundTask(_ id: Int) {}
    }

    private var sandbox: Sandbox!

    override func setUp() async throws {
        sandbox = try Sandbox()
    }

    override func tearDown() async throws {
        sandbox.remove()
    }

    private func account(unsynced: UnsyncedInfo) -> AccountController {
        let sync = SyncController(
            core: sandbox.host.core, changes: Empty().eraseToAnyPublisher(), tours: Empty().eraseToAnyPublisher(),
            routes: Empty().eraseToAnyPublisher(), pack: Empty().eraseToAnyPublisher(),
            messages: Empty().eraseToAnyPublisher(), background: NoTime())
        return AccountController(
            core: sandbox.host.core, deviceName: "Test", sync: sync, readUnsynced: { _ in unsynced })
    }

    private func ask(_ account: AccountController) async -> AccountController.SignOutQuestion? {
        account.askSignOut()
        for _ in 0..<400 where account.signOutQuestion == nil {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        return account.signOutQuestion
    }

    func testTheQuestionWarnsAboutBodyDataAlone() async {
        let info = UnsyncedInfo(
            tours: 0, media: 0, routes: 0, gear: 0, modules: 0, lists: 0, messages: 0, body: true)
        let question = await ask(account(unsynced: info))
        XCTAssertEqual(
            question?.warning,
            "Die Körperdaten auf diesem iPhone liegen nicht sicher lesbar am Server und gehen dabei verloren.")
    }

    func testTheWarningIsEmptyWhenNothingIsMissing() async {
        let info = UnsyncedInfo(
            tours: 0, media: 0, routes: 0, gear: 0, modules: 0, lists: 0, messages: 0, body: false)
        let question = await ask(account(unsynced: info))
        XCTAssertNotNil(question)
        XCTAssertEqual(question?.warning, "")
    }
}
