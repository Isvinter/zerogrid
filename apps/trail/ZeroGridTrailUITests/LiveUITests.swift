import XCTest

/// The live position. With `-liveFakes` Kim sends, and the own one runs without a
/// server; the GPS is a replayed walk, so that nothing asks for the permission. In the
/// conversation with Kim the fifth message is an own end that was not sent, the sixth
/// Kim's begin.
final class LiveUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    private func launch() -> XCUIApplication {
        let app = XCUIApplication.replaying(arguments: ["-liveFakes"])
        app.waitForStatus("map rendered") { $0.rendered }
        return app
    }

    /// The sheet, then the bar wherever the user is, and gone for good after "Beenden".
    func testSendsAndEnds() {
        let app = launch()
        XCTAssertFalse(app.liveBar.exists)
        app.openMessages()
        app.descendants(matching: .any)["messages-live"].firstMatch.tap()
        XCTAssertTrue(app.descendants(matching: .any)["live-start"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["live-hour"].isSelected, "one hour at first")
        app.buttons["live-contact-1"].tap()
        app.buttons["live-contact-2"].tap()
        app.buttons["live-go"].tap()

        // In the messages, in place of the way to the sheet.
        XCTAssertTrue(app.liveBar.waitForExistence(timeout: 10))
        XCTAssertTrue(app.buttons["live-go"].waitForNonExistence(timeout: 5), "the sheet closed")
        XCTAssertTrue(app.staticTexts["Du sendest deinen Standort an Kim"].exists)
        XCTAssertFalse(app.descendants(matching: .any)["messages-live"].exists)
        XCTAssertEqual(app.liveStop("in the list").label, "Live-Standort beenden")
        app.openKim()
        app.liveStop("in a conversation")
        app.messagesBack()

        // Over the map, and in the sheet that covers it.
        app.buttons["messages-done"].tap()
        XCTAssertTrue(app.buttons["messages-done"].waitForNonExistence(timeout: 5))
        app.liveStop("over the map")
        app.raiseSheet(to: .full)
        app.liveStop("in the sheet")
        app.openStatistics()
        app.liveStop("in the statistics")
        app.buttons["stats-done"].tap()
        XCTAssertTrue(app.buttons["stats-done"].waitForNonExistence(timeout: 5))

        // Ends at once, without a question.
        app.liveStop("in the sheet again").tap()
        XCTAssertTrue(app.liveBar.waitForNonExistence(timeout: 5))
        app.lowerSheet()
        XCTAssertFalse(app.liveBar.exists)
        app.openMessages()
        XCTAssertTrue(app.descendants(matching: .any)["messages-live"].firstMatch.waitForExistence(timeout: 5))
        XCTAssertFalse(app.liveBar.exists)
    }

    func testNothingIsSentWithoutARecipient() {
        let app = launch()
        app.openMessages()
        app.descendants(matching: .any)["messages-live"].firstMatch.tap()
        let go = app.buttons["live-go"]
        XCTAssertTrue(go.waitForExistence(timeout: 5))
        XCTAssertFalse(go.isEnabled, "nobody is chosen")
        app.buttons["live-contact-1"].tap()
        XCTAssertTrue(go.isEnabled)
        app.buttons["live-contact-1"].tap()
        XCTAssertFalse(go.isEnabled)
        app.buttons["live-cancel"].tap()
        XCTAssertTrue(go.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.liveBar.exists)

        // From a conversation the other one is chosen.
        app.openKim()
        app.plus("live")
        XCTAssertTrue(go.waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["live-contact-1"].isSelected)
        XCTAssertTrue(go.isEnabled)
    }

    /// A tap on the words of the bar opens the sheet with those who get it, over the map
    /// and over a page; on the sheet itself the words open nothing.
    func testTheBarOpensTheSheet() {
        let app = launch()
        app.openMessages()
        app.descendants(matching: .any)["messages-live"].firstMatch.tap()
        app.buttons["live-contact-1"].tap()
        app.buttons["live-go"].tap()
        XCTAssertTrue(app.liveBar.waitForExistence(timeout: 10))
        let go = app.buttons["live-go"]
        XCTAssertTrue(go.waitForNonExistence(timeout: 5))

        // Over a conversation, then on the sheet itself.
        app.openKim()
        app.frontChange().tap()
        XCTAssertTrue(go.waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["live-contact-1"].isSelected, "who gets it now")
        XCTAssertFalse(app.buttons["live-contact-2"].isSelected)
        XCTAssertFalse(
            app.buttons.matching(identifier: "live-change").allElementsBoundByIndex.contains { $0.isHittable },
            "the bar on the sheet opens nothing")
        app.buttons["live-cancel"].tap()
        XCTAssertTrue(go.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.liveBar.exists, "a cancel there does not end what runs")
        app.messagesBack()

        // Over the map: a second one is added.
        app.buttons["messages-done"].tap()
        XCTAssertTrue(app.buttons["messages-done"].waitForNonExistence(timeout: 5))
        app.frontChange().tap()
        XCTAssertTrue(go.waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["live-contact-1"].isSelected)
        app.buttons["live-contact-2"].tap()
        go.tap()
        XCTAssertTrue(go.waitForNonExistence(timeout: 10))
        let others = app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "und 1 weitere Person"))
        XCTAssertTrue(others.firstMatch.waitForExistence(timeout: 5), "two get it now")
    }

    /// On an iPhone on its side the sheet covers the map at every step: there it shows the bar.
    func testTheBarShowsOnAnIPhoneOnItsSide() {
        let app = launch()
        app.openMessages()
        app.descendants(matching: .any)["messages-live"].firstMatch.tap()
        XCTAssertTrue(app.buttons["live-go"].waitForExistence(timeout: 5))
        app.buttons["live-contact-1"].tap()
        app.buttons["live-go"].tap()
        XCTAssertTrue(app.buttons["live-go"].waitForNonExistence(timeout: 5))
        app.buttons["messages-done"].tap()
        XCUIDevice.shared.orientation = .landscapeLeft
        addTeardownBlock { XCUIDevice.shared.orientation = .portrait }
        Thread.sleep(forTimeInterval: 2)
        app.liveStop("on its side")
    }

    /// Above the page of iOS that exports a tour, raised to the top, the bar stays clear of
    /// the status bar.
    func testTheBarAboveTheExportIsBelowTheStatusBar() throws {
        let app = launch()
        app.startRecording()
        app.waitForStatus("first point") { $0.values["recording_xy"] != nil }
        Thread.sleep(forTimeInterval: 3)
        app.raiseSheet(to: .half)
        app.buttons["recording-stop"].tap()
        XCTAssertTrue(app.buttons["track-save"].waitForExistence(timeout: 5))
        app.buttons["track-save"].tap()
        XCTAssertTrue(app.buttons["track-save"].waitForNonExistence(timeout: 5))
        app.openMessages()
        app.descendants(matching: .any)["messages-live"].firstMatch.tap()
        XCTAssertTrue(app.buttons["live-go"].waitForExistence(timeout: 5))
        app.buttons["live-contact-1"].tap()
        app.buttons["live-go"].tap()
        XCTAssertTrue(app.buttons["live-go"].waitForNonExistence(timeout: 5))
        app.buttons["messages-done"].tap()
        app.openTour(1)
        let export = app.buttons["tour-export"]
        XCTAssertTrue(export.waitForExistence(timeout: 5))
        app.raiseSheet(to: .full)
        export.tap()
        XCTAssertTrue(app.otherElements["ActivityListView"].waitForExistence(timeout: 15))
        let share = app.otherElements["ActivityListView"]
        share.swipeUp()
        Thread.sleep(forTimeInterval: 1)
        XCTAssertTrue(share.exists, "the page of iOS is still open")
        // The bar above the page of iOS is the highest one; it can be hit, below the status bar.
        let stops = app.buttons.matching(identifier: "live-stop").allElementsBoundByIndex
        let stop = try XCTUnwrap(stops.min { $0.frame.minY < $1.frame.minY })
        let window = app.windows.firstMatch.frame
        let statusBar = window.width > window.height ? 24.0 : 54.0
        XCTAssertTrue(stop.isHittable, "\(stop.frame)")
        XCTAssertGreaterThanOrEqual(stop.frame.minY, window.minY + statusBar, "\(stop.frame)")
    }

    /// The sign in the list, the button at the name, the dot and its card.
    func testShowsAPersonOnTheMap() {
        let app = launch()
        // The own position, from which "Route hierher" starts.
        app.buttons["center-location"].tap()
        XCTAssertTrue(app.staticTexts["location-accuracy"].waitForExistence(timeout: 10))
        app.openMessages()
        XCTAssertTrue(app.descendants(matching: .any)["live-mark-1"].waitForExistence(timeout: 5))
        app.showKim()

        app.tapPerson()
        XCTAssertTrue(app.staticTexts["point-title"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["point-title"].label.hasPrefix("Kim · "), app.staticTexts["point-title"].label)
        XCTAssertTrue(app.buttons["route-here"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["guide-here"].exists)
        XCTAssertFalse(app.buttons["point-send-to"].exists, "where somebody is is not sent on")
    }

    /// Also with "Wegpunkte setzen" on.
    func testATapOnAPersonSetsNoWaypoint() {
        let app = launch()
        app.setWaypointMode(true)
        app.openMessages()
        app.showKim()
        app.tapPerson()
        XCTAssertTrue(app.staticTexts["point-title"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.mapStatus.int("waypoints"), 0)
        app.buttons["point-close"].tap()
        XCTAssertTrue(app.staticTexts["point-title"].waitForNonExistence(timeout: 5))
        XCTAssertEqual(app.mapStatus.int("waypoints"), 0)
    }

    /// The end that the server did not take says so under its line.
    func testANoteThatWasNotSentCanBeSentAgain() {
        let app = launch()
        app.openMessages()
        app.openKim()
        let note = app.descendants(matching: .any)["message-live-6"].firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 5))
        XCTAssertTrue(note.label.hasPrefix("Kim: Live-Standort gestartet · "), note.label)
        XCTAssertTrue(app.buttons["message-remove-5"].exists)
        app.buttons["message-retry-5"].tap()
        XCTAssertTrue(app.buttons["message-retry-5"].waitForNonExistence(timeout: 5))
    }
}

private extension XCUIApplication {
    /// The words of the bar of the page in front.
    func frontChange(file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let all = buttons.matching(identifier: "live-change")
        let end = Date().addingTimeInterval(5)
        repeat {
            if let front = all.allElementsBoundByIndex.first(where: { $0.exists && $0.isHittable }) { return front }
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        } while Date() < end
        XCTFail("no live-change in front", file: file, line: line)
        return all.firstMatch
    }

    /// Any bar, to tell whether one is there at all.
    var liveBar: XCUIElement { descendants(matching: .any)["live-bar"].firstMatch }

    /// "Beenden" of the page in front: that of a page or the map below it cannot be hit.
    @discardableResult
    func liveStop(_ place: String, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let all = buttons.matching(identifier: "live-stop")
        let end = Date().addingTimeInterval(5)
        repeat {
            if let front = all.allElementsBoundByIndex.first(where: { $0.exists && $0.isHittable }) { return front }
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        } while Date() < end
        XCTFail("no \"Beenden\" that can be hit \(place)", file: file, line: line)
        return all.firstMatch
    }

    /// From the list into the conversation with Kim.
    func openKim(file: StaticString = #filePath, line: UInt = #line) {
        let row = descendants(matching: .any)["messages-chat-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5), "Kim", file: file, line: line)
        row.tap()
        XCTAssertTrue(buttons["live-person"].waitForExistence(timeout: 5), "live-person", file: file, line: line)
    }

    /// From the list by the button at Kim's name to the map.
    func showKim(file: StaticString = #filePath, line: UInt = #line) {
        openKim(file: file, line: line)
        XCTAssertTrue(buttons["live-person"].isEnabled, file: file, line: line)
        buttons["live-person"].tap()
        XCTAssertTrue(buttons["live-person"].waitForNonExistence(timeout: 5), "the messages", file: file, line: line)
        XCTAssertTrue(
            descendants(matching: .any)["live-dot-1"].waitForExistence(timeout: 5), "the dot", file: file, line: line)
    }

    /// Taps where the first person stands on the map: the dots take no taps themselves.
    func tapPerson(file: StaticString = #filePath, line: UInt = #line) {
        let places = mapStatus.values["people_xy"]?.split(separator: ";").first?.split(separator: ",")
        let at = (places ?? []).compactMap { Double($0) }
        guard at.count == 2 else { return XCTFail("people_xy: \(mapStatus.values)", file: file, line: line) }
        coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: at[0], dy: at[1])).tap()
    }
}
