import XCTest

/// The tab "Einstellungen": its overview, its pages and the ways to them.
final class SettingsUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// Each row opens its page, and "‹ Einstellungen" leads back to the overview.
    func testEveryPageOpensAndReturns() {
        // A server address, so that "Konto" can be opened; nothing answers there.
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-serverSource", "http://127.0.0.1:9"])
        app.waitForStatus("map rendered") { $0.rendered }
        app.openTab("settings")

        let pages: [(row: String, element: String)] = [
            ("account-entry", "account-login"),
            ("settings-connections", "pair-scan"),
            ("settings-mapLook", "base-summer"),
            ("settings-routePresets", "preset-reset-hike"),
            ("settings-navigation", "deviation-sound"),
            ("settings-recording", "rest-dwell"),
            ("settings-tripTiles", "trip-choice-speed"),
            ("settings-about", "about-version"),
        ]
        for page in pages {
            let row = app.descendants(matching: .any)[page.row]
            XCTAssertTrue(row.waitForExistence(timeout: 5), page.row)
            row.tap()
            XCTAssertTrue(
                app.descendants(matching: .any)[page.element].waitForExistence(timeout: 5),
                "\(page.element) on the page of \(page.row)")
            app.settingsBack()
            XCTAssertTrue(row.waitForExistence(timeout: 5), "back at the overview from \(page.row)")
        }
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
    }

    /// "Winter" and "Dunkel" on "Darstellung" change the map; Dunkel stays after a restart.
    func testMapLookAppliesToTheMap() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        app.openSettingsPage("mapLook")
        XCTAssertTrue(app.navigationBars["Darstellung"].waitForExistence(timeout: 5))
        app.buttons["base-winter"].tap()
        app.buttons["look-dark"].tap()
        XCTAssertTrue(app.sliders["slope-opacity"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.sliders["relief-strength"].exists)
        XCTAssertTrue(app.buttons["base-winter"].isSelected)
        XCTAssertTrue(app.buttons["look-dark"].isSelected)
        app.lowerSheet()
        app.waitForStatus("dark winter map") {
            $0.values["base"] == "topo-winter" && $0.values["dark"] == "1" && $0.rendered
        }
        app.terminate()

        let again = XCUIApplication()
        again.launchArguments = ["-selftest"]
        again.launch()
        again.waitForStatus("dark after the restart") { $0.rendered && $0.values["dark"] == "1" }
    }

    /// "Wegewahl" names the sports whose preset differs; "Zurücksetzen" brings back "Standard".
    func testRoutePresetsNameTheChangedSports() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        app.openTab("settings")
        let row = app.descendants(matching: .any)["settings-routePresets"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Standard"), row.label)
        row.tap()

        let slider = app.sliders["preset-hike-max_hiking_difficulty"]
        let reset = app.buttons["preset-reset-hike"]
        XCTAssertTrue(slider.waitForExistence(timeout: 5))
        XCTAssertEqual(slider.value as? String, "T3")
        XCTAssertFalse(reset.isEnabled, "nothing to reset at the defaults")
        slider.adjust(toNormalizedSliderPosition: 1)
        XCTAssertEqual(slider.value as? String, "T6")
        XCTAssertTrue(reset.isEnabled)
        app.settingsBack()
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Angepasst: Wandern"), row.label)

        row.tap()
        XCTAssertTrue(reset.waitForExistence(timeout: 5))
        reset.tap()
        XCTAssertEqual(slider.value as? String, "T3")
        XCTAssertFalse(reset.isEnabled)
        app.settingsBack()
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Standard"), row.label)
    }

    /// The tiles chosen on "Unterwegs-Daten" are the ones a trip shows; six at most;
    /// "Voreinstellung" brings back the six of the start.
    func testChoosingTripTiles() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.openSettingsPage("tripTiles")

        let speed = app.buttons["trip-choice-speed"]
        let clock = app.buttons["trip-choice-clock"]
        XCTAssertTrue(speed.waitForExistence(timeout: 5))
        XCTAssertEqual(speed.value as? String, "gewählt")
        speed.tap()
        XCTAssertNotEqual(speed.value as? String, "gewählt")
        app.revealInSheet(clock)
        clock.tap()
        XCTAssertEqual(clock.value as? String, "gewählt")
        app.lowerSheet()

        app.startRecording()
        XCTAssertTrue(app.staticTexts["recording-distance"].waitForExistence(timeout: 10))
        app.raiseSheet(to: .half)
        XCTAssertTrue(app.descendants(matching: .any)["trip-tile-clock"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.descendants(matching: .any)["trip-tile-speed"].exists)

        // Six are chosen: the others wait until one is left out.
        app.openSettingsPage("tripTiles")
        XCTAssertTrue(app.staticTexts["trip-full"].waitForExistence(timeout: 5))
        let time = app.buttons["trip-choice-time"]
        app.revealInSheet(time)
        XCTAssertFalse(time.isEnabled)
        XCTAssertFalse(speed.isEnabled)

        let defaults = app.buttons["trip-defaults"]
        app.revealInSheet(defaults)
        defaults.tap()
        // The overview names the chosen ones in their order.
        app.settingsBack()
        let row = app.descendants(matching: .any)["settings-tripTiles"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Tempo · Höhe · Aufstieg · Ø Tempo · Strecke · Noch bis Ziel"), row.label)
    }

    /// "Anpassen" below the tiles draws the sheet up to "Unterwegs-Daten".
    func testCustomizeLinkOpensTripTiles() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.startRecording()
        XCTAssertTrue(app.staticTexts["recording-distance"].waitForExistence(timeout: 10))
        app.raiseSheet(to: .half)

        let customize = app.buttons["trip-customize"]
        XCTAssertTrue(customize.waitForExistence(timeout: 5))
        customize.tap()
        XCTAssertTrue(app.buttons["trip-choice-speed"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
        XCTAssertTrue(app.buttons["tab-settings"].isSelected)
        app.revealInSheet(app.buttons["trip-defaults"])
    }
}
