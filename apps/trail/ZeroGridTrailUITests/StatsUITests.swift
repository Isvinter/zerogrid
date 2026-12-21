import XCTest

final class StatsUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// The replayed walk is stamped from now: it lies in this year and in the last four weeks.
    func testStatisticsOfARecordedTour() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.recordWalk()

        app.openStatistics()
        let tours = app.descendants(matching: .any)["stats-tile-tours"]

        // "Gesamt" first: whatever the date, the tour counts there.
        app.buttons["stats-period-all"].tap()
        app.waitForTourCount(tours, "1", previous: nil)
        XCTAssertTrue(app.descendants(matching: .any)["stats-chart"].waitForExistence(timeout: 5))
        let record = app.buttons["stats-record-longest_tour"]
        XCTAssertTrue(record.waitForExistence(timeout: 5))
        // The name given when recording: "2026-12-10 10:05 Wandern".
        let named = (record.value as? String ?? "")
            .range(of: #"\d{4}-\d\d-\d\d \d\d:\d\d Wandern"#, options: .regularExpression)
        XCTAssertNotNil(named, record.value as? String ?? "-")

        app.buttons["stats-metric-distance"].tap()
        app.waitForTourCount(tours, "1", previous: nil)
        XCTAssertTrue(app.descendants(matching: .any)["stats-chart"].exists)
        XCTAssertTrue(record.exists)

        // The fifth tile and the measure "Energie": with or without body data, the tile is there.
        XCTAssertTrue(app.descendants(matching: .any)["stats-tile-energy"].waitForExistence(timeout: 5))
        let energy = app.buttons["stats-metric-energy"]
        XCTAssertTrue(energy.waitForExistence(timeout: 5))
        energy.tap()
        app.waitForTourCount(tours, "1", previous: nil)
        XCTAssertTrue(app.descendants(matching: .any)["stats-tile-energy"].exists)
        XCTAssertTrue(app.descendants(matching: .any)["stats-chart"].exists)
        app.buttons["stats-metric-distance"].tap()
        app.waitForTourCount(tours, "1", previous: nil)

        // The tile keeps its count across the switch; the note of the period before tells
        // that the answer of the new period is there: "<year before>: …", "davor: …".
        let year = Calendar.current.component(.year, from: Date())
        app.buttons["stats-period-year"].tap()
        app.waitForTourCount(tours, "1", previous: "\(year - 1):")
        app.buttons["stats-period-weeks"].tap()
        app.waitForTourCount(tours, "1", previous: "davor:")

        app.buttons["stats-period-year"].tap()
        let next = app.buttons["stats-year-next"]
        XCTAssertTrue(next.waitForExistence(timeout: 5))
        XCTAssertFalse(next.isEnabled, "no year after the current one")

        // A record opens its tour below the closed page.
        app.buttons["stats-period-all"].tap()
        XCTAssertTrue(record.waitForExistence(timeout: 5))
        app.revealInSheet(record)
        record.tap()
        XCTAssertTrue(app.buttons["stats-done"].waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["track-title"].waitForExistence(timeout: 5))
    }

    func testEmptyStatistics() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }

        app.openStatistics()
        XCTAssertTrue(app.staticTexts["stats-empty"].waitForExistence(timeout: 10))
        XCTAssertFalse(app.descendants(matching: .any)["stats-tile-tours"].exists)
        XCTAssertFalse(app.descendants(matching: .any)["stats-chart"].exists)

        app.buttons["stats-done"].tap()
        XCTAssertTrue(app.buttons["stats-done"].waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["stats-open"].waitForExistence(timeout: 5))
    }
}

private extension XCUIApplication {
    /// Waits until the answer for the period chosen is there (no progress) and the tile
    /// "Touren" shows `count` as its figure: its label reads "Touren, <count>, <note>", the
    /// note of the period before being "2025: 0" for a year, "davor: 0" for four weeks and
    /// missing under "Gesamt". `previous` is the start of that note, nil for none.
    func waitForTourCount(
        _ tile: XCUIElement, _ count: String, previous: String?, file: StaticString = #filePath,
        line: UInt = #line
    ) {
        XCTAssertTrue(
            descendants(matching: .any)["stats-progress"].waitForNonExistence(timeout: 10), "still loading",
            file: file, line: line)
        XCTAssertTrue(tile.waitForExistence(timeout: 10), "tile Touren", file: file, line: line)
        let figure = NSPredicate(format: "label MATCHES %@", #"^Touren\W+\#(count)(\D.*)?$"#)
        // Only the notes of the period before hold a colon.
        let note = previous.map { NSPredicate(format: "label CONTAINS %@", $0) }
            ?? NSPredicate(format: "NOT (label CONTAINS %@)", ":")
        let shows = NSCompoundPredicate(andPredicateWithSubpredicates: [figure, note])
        let found = XCTWaiter().wait(
            for: [XCTNSPredicateExpectation(predicate: shows, object: tile)], timeout: 10)
        XCTAssertEqual(found, .completed, "Touren: \(tile.exists ? tile.label : "-")", file: file, line: line)
    }
}
