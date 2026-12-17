import XCTest
@testable import ZeroGridTrail

final class AccountTextsTests: XCTestCase {
    private func claim(
        tours: UInt64 = 0, routes: UInt64 = 0, flights: UInt64 = 0, gear: UInt64 = 0, modules: UInt64 = 0
    ) -> String {
        AccountTexts.claim(
            tours: tours, routes: routes, flights: flights, gear: gear, modules: modules, owner: .named("alex"))
    }

    func testClaimOfOneEntryIsSingular() {
        let rest = "auf diesem iPhone gehört künftig zum Konto ‚alex‘."
        XCTAssertEqual(claim(tours: 1), "Die Tour \(rest)")
        XCTAssertEqual(claim(routes: 1), "Die Route \(rest)")
        XCTAssertEqual(claim(flights: 1), "Der Flug \(rest)")
        XCTAssertEqual(claim(gear: 1), "Der Gegenstand \(rest)")
        XCTAssertEqual(claim(modules: 1), "Das Modul \(rest)")
    }

    func testClaimOfSeveralEntriesIsPlural() {
        let rest = "auf diesem iPhone gehören künftig zum Konto ‚alex‘."
        XCTAssertEqual(claim(tours: 2), "Die 2 Touren \(rest)")
        XCTAssertEqual(claim(tours: 1, routes: 1), "Die 1 Tour und 1 Route \(rest)")
    }
}
