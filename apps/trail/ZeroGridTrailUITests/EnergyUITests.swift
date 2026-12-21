import XCTest

/// The energy of a tour: body data on their page, the line "Energie" at the tour, its extra load, and the
/// way from "Körperdaten fehlen" to the page.
final class EnergyUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// A wrong height shows the range below its field and keeps the input; corrected, the body data are
    /// saved and the tour shows its number. Another extra load changes it; no number changes nothing.
    func testBodyDataGiveTheTourItsEnergy() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        // The whole replay (about 1 km, 60 m up): the number is well above "unter 10 kcal".
        app.recordWalk(seconds: 40)

        app.openSettingsPage("body")
        let year = app.textFields["body-birth-year"]
        XCTAssertTrue(year.waitForExistence(timeout: 5))
        year.tap()
        year.typeText("1985")
        let height = app.textFields["body-height"]
        height.tap()
        height.typeText("30")
        let weight = app.textFields["body-weight"]
        weight.tap()
        weight.typeText("70")
        app.closeBodyKeyboard()
        app.buttons["body-save"].tap()
        let heightError = app.staticTexts["body-error-height"]
        XCTAssertTrue(heightError.waitForExistence(timeout: 10))
        XCTAssertEqual(heightError.label, "Die Größe muss zwischen 80 und 250 cm liegen.")
        XCTAssertEqual(height.value as? String, "30", "the input stays")
        XCTAssertFalse(app.staticTexts["body-saved"].exists)

        height.tap()
        height.replaceNumber("178")
        app.closeBodyKeyboard()
        app.buttons["body-save"].tap()
        XCTAssertTrue(app.staticTexts["body-saved"].waitForExistence(timeout: 10))
        XCTAssertFalse(heightError.exists)

        app.openTour(1)
        app.raiseSheet(to: .full)
        let energy = app.staticTexts["track-energy"]
        XCTAssertTrue(energy.waitForExistence(timeout: 5))
        app.revealInSheet(energy)
        XCTAssertTrue(energy.label.hasPrefix("ca. ") && energy.label.contains("kcal"), energy.label)
        XCTAssertFalse(app.buttons["track-energy-body"].exists)
        let before = energy.label

        // 10 kg more: the number follows once the field is left with "Fertig".
        let load = app.textFields["track-load"]
        XCTAssertTrue(load.waitForExistence(timeout: 5))
        app.revealInSheet(load)
        load.tap()
        load.typeText("10")
        let done = app.buttons["track-load-done"]
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        done.tap()
        expectation(for: NSPredicate(format: "label != %@", before), evaluatedWith: energy)
        waitForExpectations(timeout: 10)
        let changed = energy.label
        XCTAssertTrue(changed.hasPrefix("ca. ") && changed.contains("kcal"), changed)
        XCTAssertEqual(load.value as? String, "10")
        XCTAssertFalse(app.staticTexts["track-load-error"].exists)

        // No number: the hint below the field, the input stays and the line is unchanged. The decimal
        // keyboard has no letters; nine digits are no weight either.
        load.tap()
        load.replaceNumber("123456789")
        done.tap()
        let hint = app.staticTexts["track-load-error"]
        XCTAssertTrue(hint.waitForExistence(timeout: 5))
        XCTAssertEqual(hint.label, "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.")
        XCTAssertEqual(load.value as? String, "123456789")
        XCTAssertEqual(energy.label, changed)
    }

    /// The extra load typed when saving a bike tour is the tour's, and the next bike tour starts with it.
    /// Whole kilograms: the decimal key of the keyboard depends on the language of the simulator.
    func testTheLoadOfTheSaveQuestionStaysWithTheTourAndComesBack() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.startRecording("bike")
        let distance = app.staticTexts["recording-distance"]
        XCTAssertTrue(distance.waitForExistence(timeout: 10))
        expectation(for: NSPredicate(format: "label != %@", "0 m"), evaluatedWith: distance)
        waitForExpectations(timeout: 20)
        app.raiseSheet(to: .half)
        app.buttons["recording-stop"].tap()

        let saveLoad = app.textFields["save-track-load"]
        XCTAssertTrue(saveLoad.waitForExistence(timeout: 5))
        XCTAssertEqual(saveLoad.value as? String ?? "", "", "nothing remembered after -resetData")
        if !saveLoad.isHittable { app.lowerSheet() }
        saveLoad.tap()
        saveLoad.typeText("4")
        let done = app.buttons["save-track-load-done"]
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        done.tap()
        app.tapSaveTrack()
        XCTAssertTrue(app.buttons["track-save"].waitForNonExistence(timeout: 5))

        app.openTour(1)
        app.raiseSheet(to: .full)
        let load = app.textFields["track-load"]
        XCTAssertTrue(load.waitForExistence(timeout: 5))
        app.revealInSheet(load)
        XCTAssertEqual(load.value as? String, "4")

        // A second bike tour proposes the same load. The first used up the replay: a new start plays it
        // again, without -resetData (which would forget the load) and without importing the region again.
        app.terminate()
        var arguments = app.launchArguments.filter { $0 != "-resetData" }
        if let flag = arguments.firstIndex(of: "-importFixture") { arguments.removeSubrange(flag...flag + 1) }
        app.launchArguments = arguments
        app.launch()
        app.waitForStatus("map rendered") { $0.rendered }
        XCTAssertTrue(app.buttons["record"].waitForExistence(timeout: 5))
        app.startRecording("bike")
        XCTAssertTrue(distance.waitForExistence(timeout: 10))
        expectation(for: NSPredicate(format: "label != %@", "0 m"), evaluatedWith: distance)
        waitForExpectations(timeout: 20)
        app.raiseSheet(to: .half)
        app.buttons["recording-stop"].tap()
        XCTAssertTrue(saveLoad.waitForExistence(timeout: 5))
        XCTAssertEqual(saveLoad.value as? String, "4")
    }

    /// Without body data the line says so and leads to their page; the tour stays chosen below it.
    func testMissingBodyDataLeadToTheirPage() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.recordWalk()

        app.openTour(1)
        app.raiseSheet(to: .full)
        let missing = app.buttons["track-energy-body"]
        XCTAssertTrue(missing.waitForExistence(timeout: 5))
        XCTAssertTrue(missing.label.contains("Körperdaten fehlen"), missing.label)
        XCTAssertFalse(app.staticTexts["track-energy"].exists, "no number")
        // A hike: the extra load can be given already.
        XCTAssertTrue(app.textFields["track-load"].exists)
        missing.tap()
        XCTAssertTrue(app.textFields["body-height"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["tab-settings"].isSelected)
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
    }
}

extension XCUIApplication {
    /// "Fertig" above the number keyboard of the page "Körperdaten", if the keyboard is there.
    func closeBodyKeyboard() {
        let done = buttons["body-keyboard-done"]
        if done.exists { done.tap() }
    }
}
