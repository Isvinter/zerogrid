import XCTest

/// The self-test status of the app: `key=value` pairs.
struct MapStatus {
    let values: [String: String]

    init(_ text: String) {
        var values: [String: String] = [:]
        for pair in text.split(separator: " ") {
            let parts = pair.split(separator: "=", maxSplits: 1)
            if parts.count == 2 { values[String(parts[0])] = String(parts[1]) }
        }
        self.values = values
    }

    func int(_ key: String) -> Int { values[key].flatMap(Int.init) ?? -1 }
    func double(_ key: String) -> Double? { values[key].flatMap(Double.init) }
    var rendered: Bool { values["rendered"] == "1" }
    /// The step of the sheet: `collapsed`, `half` or `full`.
    var sheet: String { values["sheet"] ?? "" }
}

extension XCUIApplication {
    /// Starts the app in self-test mode without regions, or with a fixture
    /// (`mini`, or `mini-contours` with contour lines), at zoom 11 or `zoom`.
    static func selftest(
        withMini: Bool, fixture: String = "mini", zoom: Double? = nil, arguments: [String] = [],
        beforeLaunch: (XCUIApplication) -> Void = { _ in }
    ) -> XCUIApplication {
        let app = XCUIApplication()
        beforeLaunch(app)
        app.launchArguments = ["-selftest", "-resetData"]
        if withMini, let package = Bundle(for: MapUITests.self).url(forResource: fixture, withExtension: nil) {
            // The simulator shares the Mac's file system, so the app can copy from here.
            app.launchArguments += ["-importFixture", package.path]
        }
        if let zoom {
            app.launchArguments += ["-startZoom", String(zoom)]
        }
        app.launchArguments += arguments
        app.launch()
        return app
    }

    var mapStatus: MapStatus {
        MapStatus(otherElements["map-status"].value as? String ?? "")
    }

    /// Waits until the status fulfils `condition` and returns it.
    @discardableResult
    func waitForStatus(
        _ what: String, timeout: TimeInterval = 20, file: StaticString = #filePath, line: UInt = #line,
        _ condition: (MapStatus) -> Bool
    ) -> MapStatus {
        let end = Date().addingTimeInterval(timeout)
        var status = mapStatus
        while !condition(status) && Date() < end {
            Thread.sleep(forTimeInterval: 0.3)
            status = mapStatus
        }
        XCTAssertTrue(condition(status), "\(what): \(status.values)", file: file, line: line)
        return status
    }
}

final class MapUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    func testMapRendersFromCore() {
        let app = XCUIApplication.selftest(withMini: true)

        let status = app.waitForStatus("map rendered") { $0.rendered }

        XCTAssertEqual(status.list("regions"), ["mini:1"])
        XCTAssertGreaterThan(status.int("served"), 0, "MapLibre did not ask the URL protocol")
        XCTAssertEqual(status.int("failed"), 0)
        XCTAssertFalse(app.staticTexts["no-region-hint"].exists)
        // The sheet starts at its lower step.
        XCTAssertEqual(status.sheet, "collapsed")
        XCTAssertEqual(app.otherElements["sheet-step"].value as? String, "collapsed")
    }

    func testEmptyStartShowsHint() {
        let app = XCUIApplication.selftest(withMini: false)

        let status = app.waitForStatus("map rendered") { $0.rendered }

        XCTAssertEqual(status.list("regions"), [])
        XCTAssertEqual(status.int("failed"), 0)
        // Nothing is installed, so nothing is asked for.
        XCTAssertEqual(status.int("served"), 0)
        XCTAssertEqual(status.int("empty"), 0)
        let hint = app.staticTexts["no-region-hint"]
        XCTAssertTrue(hint.exists)
        XCTAssertTrue(hint.label.contains("Noch keine Region installiert"))
        XCTAssertTrue(app.buttons["regions-hint-open"].exists)
    }

    /// The package brings contour lines: the map draws them, in both styles.
    func testContoursRendered() throws {
        let app = XCUIApplication.selftest(withMini: true, fixture: "mini-contours", zoom: 13)

        let summer = app.waitForStatus("contour lines drawn") { $0.rendered && $0.int("contours") > 0 }
        XCTAssertEqual(summer.list("regions").count, 1)
        XCTAssertEqual(summer.int("failed"), 0)
        XCTAssertEqual(try XCTUnwrap(summer.double("zoom")), 13, accuracy: 0.01)

        app.tapMapLook("base-winter")
        let winter = app.waitForStatus("contour lines drawn in winter") {
            $0.values["base"] == "topo-winter" && $0.rendered && $0.int("contours") > 0
        }
        XCTAssertEqual(winter.int("failed"), 0)
    }

    /// A package without contour lines still works; the map just has none.
    func testNoContoursWithoutContourTiles() {
        let app = XCUIApplication.selftest(withMini: true, zoom: 13)

        let status = app.waitForStatus("map rendered") { $0.rendered && $0.values["contours"] != nil }

        XCTAssertEqual(status.int("contours"), 0)
        XCTAssertEqual(status.int("failed"), 0)
    }

    /// Switches the base on "Darstellung" and waits, with the sheet lowered, for the map.
    private func switchTo(_ base: String, in app: XCUIApplication) -> MapStatus {
        app.tapMapLook("base-\(base)")
        return app.waitForStatus("\(base) map rendered") { $0.values["base"] == "topo-\(base)" && $0.rendered }
    }

    /// At the top step the sheet leaves its room to the tabs: neither the totals nor the controls.
    func testTopStepLeavesTheRowsToTheTabs() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        XCTAssertTrue(app.staticTexts["plan-totals"].exists)
        XCTAssertTrue(app.buttons["record"].exists)

        app.raiseSheet(to: .full)
        XCTAssertTrue(app.buttons["tab-routes"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.staticTexts["plan-totals"].exists)
        XCTAssertFalse(app.buttons["record"].exists)
        XCTAssertFalse(app.buttons["plan-profile"].exists)

        app.raiseSheet(to: .half)
        XCTAssertTrue(app.staticTexts["plan-totals"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["record"].exists)
    }

    /// During a recording without a route the page "Route" stands beside "Unterwegs".
    func testRoutePageWhileRecordingWithoutRoute() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.startRecording()
        XCTAssertTrue(app.staticTexts["recording-distance"].waitForExistence(timeout: 10))
        app.raiseSheet(to: .half)
        XCTAssertTrue(app.buttons["half-trip"].waitForExistence(timeout: 5))
        let route = app.buttons["half-route"]
        XCTAssertTrue(route.exists)
        route.tap()
        XCTAssertTrue(route.isSelected)
        XCTAssertEqual(app.mapStatus.int("waypoints"), 0)
    }

    /// With "Dunkel" the page "Route" of the half step has "Relief" at its top, also without a
    /// route, with the same value as the page "Darstellung".
    func testReliefSliderOnTheHalfStep() {
        let app = XCUIApplication.selftest(withMini: true, zoom: 13)
        app.waitForStatus("map rendered") { $0.rendered }
        let slider = app.sliders["relief-strength"]
        app.raiseSheet(to: .half)
        XCTAssertFalse(slider.exists, "only with Dunkel")

        app.tapMapLook("look-dark")
        app.waitForStatus("dark map rendered") { $0.values["dark"] == "1" && $0.rendered }
        app.raiseSheet(to: .half)
        XCTAssertTrue(slider.waitForExistence(timeout: 5))
        XCTAssertFalse(app.sliders["slope-opacity"].exists, "only with Winter")
        slider.adjust(toNormalizedSliderPosition: 0.7)
        app.waitForStatus("relief shown", timeout: 5) { $0.values["relief"] == "1" }
        let value = slider.value as? String

        app.openSettingsPage("mapLook")
        XCTAssertTrue(app.navigationBars["Darstellung"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.sliders["relief-strength"].value as? String, value, "one value at both places")
    }

    func testLightStaysDefault() {
        let app = XCUIApplication.selftest(withMini: true)
        let status = app.waitForStatus("map rendered") { $0.rendered }
        XCTAssertEqual(status.values["dark"], "0")
        app.openSettingsPage("mapLook")
        XCTAssertTrue(app.buttons["look-light"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["look-light"].isSelected)
        XCTAssertFalse(app.sliders["relief-strength"].exists)
    }

    func testReliefSliderHidesAndShows() {
        let app = XCUIApplication.selftest(withMini: true, fixture: "mini-contours", zoom: 13)
        app.waitForStatus("map rendered") { $0.rendered }
        app.tapMapLook("look-dark")
        // Without relief, the dark map still draws the contour lines.
        app.waitForStatus("dark map with contour lines, no relief") {
            $0.values["dark"] == "1" && $0.rendered && $0.values["relief"] == "0" && $0.int("contours") > 0
        }

        app.openSettingsPage("mapLook")
        let slider = app.sliders["relief-strength"]
        slider.adjust(toNormalizedSliderPosition: 0.7)
        app.waitForStatus("relief shown", timeout: 5) { $0.values["relief"] == "1" }
        slider.adjust(toNormalizedSliderPosition: 0)
        app.lowerSheet()
        app.waitForStatus("relief hidden, contour lines kept", timeout: 5) {
            $0.values["relief"] == "0" && $0.int("contours") > 0
        }
    }

    func testReliefWithoutContours() {
        let app = XCUIApplication.selftest(withMini: true, zoom: 13)
        app.waitForStatus("map rendered") { $0.rendered }
        app.tapMapLook("look-dark")
        app.waitForStatus("dark map rendered") { $0.values["dark"] == "1" && $0.rendered }
        app.openSettingsPage("mapLook")
        app.sliders["relief-strength"].adjust(toNormalizedSliderPosition: 0.7)
        app.lowerSheet()
        let status = app.waitForStatus("relief shown", timeout: 5) { $0.values["relief"] == "1" }
        XCTAssertEqual(status.int("failed"), 0)
    }

    func testDarkMapSurvivesReload() throws {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        app.tapMapLook("look-dark")
        app.waitForStatus("dark map rendered") { $0.values["dark"] == "1" && $0.rendered }
        app.openSettingsPage("mapLook")
        app.sliders["relief-strength"].adjust(toNormalizedSliderPosition: 0.7)
        app.lowerSheet()
        app.waitForStatus("relief shown", timeout: 5) { $0.values["relief"] == "1" }

        let winter = switchTo("winter", in: app)
        XCTAssertEqual(winter.values["dark"], "1")
        XCTAssertEqual(winter.values["relief"], "1")
        app.openSettingsPage("mapLook")
        app.sliders["slope-opacity"].adjust(toNormalizedSliderPosition: 0.3)
        let position = Double(app.sliders["slope-opacity"].normalizedSliderPosition)
        app.lowerSheet()
        let dragged = app.waitForStatus("slope follows", timeout: 5) { abs(($0.double("slope") ?? -1) - position) <= 0.02 }

        _ = switchTo("summer", in: app)
        let back = switchTo("winter", in: app)
        XCTAssertEqual(back.values["dark"], "1")
        XCTAssertEqual(back.values["relief"], "1")
        XCTAssertEqual(try XCTUnwrap(back.double("slope")), try XCTUnwrap(dragged.double("slope")), accuracy: 0.001)
        XCTAssertEqual(back.int("failed"), 0)
    }

    func testSwitchToWinterShowsSlopeSlider() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        let slider = app.sliders["slope-opacity"]
        app.openSettingsPage("mapLook")
        XCTAssertTrue(app.buttons["base-winter"].waitForExistence(timeout: 5))
        XCTAssertFalse(slider.exists)

        let winter = switchTo("winter", in: app)
        XCTAssertEqual(winter.int("failed"), 0)
        app.openSettingsPage("mapLook")
        XCTAssertTrue(slider.waitForExistence(timeout: 5))

        let summer = switchTo("summer", in: app)
        XCTAssertEqual(summer.int("failed"), 0)
        app.openSettingsPage("mapLook")
        XCTAssertTrue(app.buttons["base-summer"].waitForExistence(timeout: 5))
        XCTAssertFalse(slider.exists)
    }

    /// The fixture has no slope tiles: the winter map still loads, its slope layer stays empty.
    func testWinterWithoutSlopeTiles() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }

        let winter = switchTo("winter", in: app)

        XCTAssertEqual(winter.int("failed"), 0)
        XCTAssertEqual(try XCTUnwrap(winter.double("slope")), 0.6, accuracy: 0.001)
    }

    func testSlopeOpacityDrag() throws {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        _ = switchTo("winter", in: app)

        app.openSettingsPage("mapLook")
        let slider = app.sliders["slope-opacity"]
        XCTAssertTrue(slider.waitForExistence(timeout: 5))
        slider.adjust(toNormalizedSliderPosition: 0.2)

        // XCUITest drags only roughly to the position; the layer has to follow the slider exactly.
        let position = Double(slider.normalizedSliderPosition)
        XCTAssertEqual(position, 0.2, accuracy: 0.1)
        app.lowerSheet()
        let dragged = app.waitForStatus("slope opacity follows the slider", timeout: 5) {
            abs(($0.double("slope") ?? -1) - position) <= 0.02
        }
        XCTAssertEqual(dragged.int("failed"), 0)

        // The opacity survives a change of style.
        _ = switchTo("summer", in: app)
        let back = switchTo("winter", in: app)
        XCTAssertEqual(try XCTUnwrap(back.double("slope")), try XCTUnwrap(dragged.double("slope")), accuracy: 0.001)
    }
}
