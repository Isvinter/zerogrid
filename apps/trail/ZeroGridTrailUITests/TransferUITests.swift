import XCTest

/// Sending tours to a Base of their own: `scripts/test.sh` starts a new
/// `share-serve --pair` for each test, when the test asks for its code.
final class TransferUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// A new pairing code from the script; it is valid once and for 10 minutes.
    private func pairCode(_ name: String = #function) throws -> String {
        guard let folder = ProcessInfo.processInfo.environment["PAIR_DIR"], !folder.isEmpty else {
            throw XCTSkip("PAIR_DIR is not set: scripts/test.sh in the simulator starts Base for these tests")
        }
        let base = URL(fileURLWithPath: folder, isDirectory: true)
        let tag = name.filter { $0.isLetter || $0.isNumber }
        let code = base.appendingPathComponent("\(tag).code")
        try? FileManager.default.removeItem(at: code)
        try Data().write(to: base.appendingPathComponent("\(tag).want"))
        let end = Date().addingTimeInterval(30)
        while Date() < end {
            if let text = try? String(contentsOf: code, encoding: .utf8) {
                try? FileManager.default.removeItem(at: code)
                XCTAssertFalse(text.isEmpty, "share-serve --pair gave no code")
                return text
            }
            Thread.sleep(forTimeInterval: 0.2)
        }
        XCTFail("no pairing code from scripts/test.sh")
        return ""
    }

    /// The app on the mini region, paired with a new Base.
    private func pairedApp(_ name: String = #function, arguments: [String] = []) throws -> XCUIApplication {
        let code = try pairCode(name)
        let app = XCUIApplication.replaying(arguments: ["-pairCode", code] + arguments)
        app.waitForStatus("map rendered") { $0.rendered }
        app.waitForStatus("paired", timeout: 30) { $0.int("paired") == 1 }
        return app
    }

    private func openTracks(_ app: XCUIApplication) {
        app.openTab("tours")
        XCTAssertTrue(app.buttons["track-row-1"].waitForExistence(timeout: 5))
    }

    private func openFirstTrack(_ app: XCUIApplication) {
        app.openTour(1)
    }

    /// The state of the first tour that shows one.
    private func status(_ app: XCUIApplication) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'send-status-'"))
            .firstMatch
    }

    private func wait(_ element: XCUIElement, label: String, timeout: TimeInterval = 60) {
        expectation(for: NSPredicate(format: "label == %@", label), evaluatedWith: element)
        waitForExpectations(timeout: timeout)
    }

    private func sendFirstTour(_ app: XCUIApplication) {
        openFirstTrack(app)
        let state = status(app)
        XCTAssertTrue(state.waitForExistence(timeout: 5))
        XCTAssertEqual(state.label, "nicht gesendet")
        let send = app.buttons["tour-send"]
        // At the half step iOS shows the sheet inset and a little smaller, and cuts off its
        // lower edge: measured at the full step.
        app.raiseSheet(to: .full)
        XCTAssertGreaterThanOrEqual(send.frame.height.rounded(), 56)
        send.tap()
        wait(state, label: "gesendet")
        XCTAssertFalse(app.staticTexts["transfer-message"].exists)
    }

    func testSendSingleTour() throws {
        let app = try pairedApp()
        app.recordWalk()
        sendFirstTour(app)
        XCTAssertTrue(app.buttons["tour-send"].exists, "sending again stays possible")
    }

    /// The replay runs once per start: a second walk in a new start, keeping data and pairing.
    private func secondWalk() -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-selftest"]
        if let track = Bundle(for: TransferUITests.self).url(
            forResource: "sylvenstein", withExtension: "gpx", subdirectory: "replay")
        {
            app.launchArguments += ["-replayGPX", track.path]
        }
        app.launch()
        app.waitForStatus("map rendered") { $0.rendered }
        app.waitForStatus("still paired") { $0.int("paired") == 1 }
        app.recordWalk()
        return app
    }

    func testSendNewToursAndCountDisappears() throws {
        let first = try pairedApp()
        first.recordWalk()
        first.terminate()
        let app = secondWalk()
        openTracks(app)
        let batch = app.buttons["tours-send-new"]
        XCTAssertTrue(batch.waitForExistence(timeout: 10))
        XCTAssertTrue(batch.label.contains("(2)"), batch.label)
        batch.tap()
        let summary = app.staticTexts["send-summary"]
        XCTAssertTrue(summary.waitForExistence(timeout: 90))
        XCTAssertEqual(summary.label, "2 gesendet")
        XCTAssertFalse(batch.exists)
        XCTAssertEqual(status(app).label, "gesendet")
    }

    /// A tour sent before is not counted again: one sent and one new is "1 gesendet".
    func testBatchSkipsSentTours() throws {
        let first = try pairedApp()
        first.recordWalk()
        sendFirstTour(first)
        first.terminate()
        let app = secondWalk()
        openTracks(app)
        let batch = app.buttons["tours-send-new"]
        XCTAssertTrue(batch.waitForExistence(timeout: 10))
        XCTAssertTrue(batch.label.contains("(1)"), batch.label)
        batch.tap()
        let summary = app.staticTexts["send-summary"]
        XCTAssertTrue(summary.waitForExistence(timeout: 90))
        XCTAssertEqual(summary.label, "1 gesendet")
        XCTAssertFalse(batch.exists)
    }

    /// A tour with a large photo, slowed down so that "Abbrechen" comes while it uploads.
    func testCancelKeepsTourUnsent() throws {
        let app = try pairedApp(arguments: ["-media-fakes", "-largePhoto", "-slowSend", "0.5"])
        app.startRecording()
        app.waitForStatus("first point") { $0.values["recording_xy"] != nil }
        app.buttons["media-photo"].tap()
        let shutter = app.buttons["camera-shutter"]
        XCTAssertTrue(shutter.waitForExistence(timeout: 5))
        shutter.tap()
        app.buttons["camera-cancel"].tap()
        app.waitForStatus("photo") { $0.int("media") == 1 }
        Thread.sleep(forTimeInterval: 3)
        app.raiseSheet(to: .half)
        app.buttons["recording-stop"].tap()
        XCTAssertTrue(app.buttons["track-save"].waitForExistence(timeout: 5))
        app.buttons["track-save"].tap()
        XCTAssertTrue(app.buttons["track-save"].waitForNonExistence(timeout: 5))

        openFirstTrack(app)
        app.buttons["tour-send"].tap()
        let progress = app.staticTexts["send-progress"]
        XCTAssertTrue(progress.waitForExistence(timeout: 10))
        expectation(for: NSPredicate(format: "label BEGINSWITH 'Wird gesendet'"), evaluatedWith: progress)
        waitForExpectations(timeout: 60)
        app.buttons["send-cancel"].tap()
        XCTAssertTrue(app.buttons["tour-send"].waitForExistence(timeout: 15))
        app.waitForStatus("send ended") { $0.int("sending") == 0 }
        XCTAssertEqual(status(app).label, "nicht gesendet")
        XCTAssertFalse(app.staticTexts["transfer-message"].exists, "a cancel shows no message")
    }

    /// "An Base senden" without a pairing leads to the page "Verbindungen" in the tab
    /// "Einstellungen", with the sheet all the way up; the tour stays chosen below it.
    func testSendWithoutPairingOpensConnections() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.recordWalk()
        app.openTour(1)
        app.buttons["tour-send"].tap()

        XCTAssertTrue(app.buttons["pair-scan"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["base-state"].exists)
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
        XCTAssertTrue(app.buttons["tab-settings"].isSelected)
        // "‹ Einstellungen" leads to the overview of the tab.
        app.settingsBack()
        XCTAssertTrue(app.descendants(matching: .any)["settings-connections"].waitForExistence(timeout: 5))
        // At the half step the tour shows again, still chosen.
        app.raiseSheet(to: .half)
        XCTAssertTrue(app.staticTexts["track-title"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["tour-send"].exists)
    }

    /// Review focus 6: "Verbindung aufheben" ends the sending only; the address
    /// the pairing code set stays, and with it the maps and routes.
    func testUnpairKeepsAddress() throws {
        let app = try pairedApp()
        // One code for both: pairing set the address of the share.
        let paired = app.waitForStatus("address from the code") { ($0.values["source"] ?? "-") != "-" }
        let source = try XCTUnwrap(paired.values["source"])

        app.openSettings()
        app.descendants(matching: .any)["settings-connections"].tap()
        let state = app.staticTexts["pair-status"]
        XCTAssertTrue(state.waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["catalog-source"].label, source)

        app.buttons["pair-remove"].tap()
        // The button of the question, not the one of the card that opened it.
        let confirm = app.buttons.matching(
            NSPredicate(format: "label == %@ AND identifier != %@", "Verbindung aufheben", "pair-remove")
        ).firstMatch
        XCTAssertTrue(confirm.waitForExistence(timeout: 5))
        confirm.tap()

        let unpaired = app.waitForStatus("unpaired") { $0.int("paired") == 0 }
        XCTAssertEqual(unpaired.values["source"], source)
        let mapsOnly = app.staticTexts["base-state"]
        XCTAssertTrue(mapsOnly.waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["catalog-source"].label, source)
        XCTAssertFalse(app.buttons["pair-remove"].exists)
    }

    func testStatusSurvivesRestart() throws {
        let app = try pairedApp()
        app.recordWalk()
        sendFirstTour(app)
        app.terminate()

        let again = XCUIApplication()
        again.launchArguments = ["-selftest"]
        again.launch()
        again.waitForStatus("map rendered") { $0.rendered }
        again.waitForStatus("still paired") { $0.int("paired") == 1 }
        openTracks(again)
        let state = status(again)
        XCTAssertTrue(state.waitForExistence(timeout: 10))
        wait(state, label: "gesendet", timeout: 10)
    }
}
