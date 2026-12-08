import XCTest

extension XCUIApplication {
    /// Starts without regions, with the share that `scripts/test.sh` runs on
    /// the Mac (`share-serve` with the fixture `mini` and the route
    /// "Sylvenstein Test") as the desktop, and waits for the map.
    /// `slow` takes the share that sends 200 KiB/s; it also offers `mini-contours`.
    static func sharing(slow: Bool = false, zoom: Double? = nil) throws -> XCUIApplication {
        let name = slow ? "SHARE_SLOW_URL" : "SHARE_URL"
        guard let source = ProcessInfo.processInfo.environment[name], !source.isEmpty else {
            throw XCTSkip("\(name) is not set (scripts/test.sh sets it)")
        }
        return sharing(source: source, zoom: zoom)
    }

    static func sharing(source: String, zoom: Double? = nil) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-selftest", "-resetData", "-catalogSource", source]
        if let zoom {
            app.launchArguments += ["-startZoom", String(zoom)]
        }
        app.launch()
        app.waitForStatus("map rendered") { $0.rendered }
        return app
    }

    /// Opens the tab "Karten" from the hint on the map and waits for the catalog.
    func openRegionsFromHint(file: StaticString = #filePath, line: UInt = #line) {
        buttons["regions-hint-open"].tap()
        waitForStatus("catalog read") { $0.values["catalog"] != nil }
        XCTAssertTrue(buttons["tab-maps"].waitForExistence(timeout: 5), file: file, line: line)
        XCTAssertTrue(buttons["tab-maps"].isSelected, "the tab Karten is chosen", file: file, line: line)
    }

    /// Taps the action `action` (`load`, `update`, `hide`) of region `id` in the tab
    /// "Karten", opening its row first if the action does not show.
    func regionAction(_ action: String, _ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let button = buttons["region-\(action)-\(id)"]
        if !button.exists {
            let row = buttons["region-row-\(id)"]
            XCTAssertTrue(row.waitForExistence(timeout: 5), "row of \(id)", file: file, line: line)
            row.tap()
        }
        XCTAssertTrue(button.waitForExistence(timeout: 5), "\(action) of \(id)", file: file, line: line)
        button.tap()
    }

    /// Loads `mini` in the open tab "Karten" and waits until it is installed.
    @discardableResult
    func loadMini() -> MapStatus {
        regionAction("load", "mini")
        return waitForStatus("mini installed", timeout: 30) { $0.list("regions") == ["mini:1"] }
    }

    /// Opens the settings; until the tab "Einstellungen" (task 6) through the
    /// temporary entry at the end of the sheet.
    func openSettings() {
        showTemporarySettings()
        let entry = buttons["open-settings"]
        XCTAssertTrue(entry.waitForExistence(timeout: 5))
        entry.tap()
        XCTAssertTrue(buttons["settings-done"].waitForExistence(timeout: 5))
    }

    /// From the open tab "Karten" to "Einstellungen → Verbindungen".
    func openConnectionsFromRegions() {
        buttons["open-connections"].firstMatch.tap()
        XCTAssertTrue(buttons["pair-scan"].waitForExistence(timeout: 5))
    }

    func closeSettings() {
        buttons["settings-done"].tap()
        XCTAssertTrue(buttons["settings-done"].waitForNonExistence(timeout: 5))
    }

    /// Lowers the sheet, which shows the tab "Karten", so that the map shows.
    func closeRegions() {
        lowerSheet()
    }
}

/// The region manager, with a real download from `share-serve` on the Mac.
final class RegionsUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    func testInstallFromDesktop() throws {
        let app = try XCUIApplication.sharing()
        let start = app.mapStatus
        XCTAssertEqual(start.list("regions"), [])
        XCTAssertEqual(start.int("served"), 0)
        // The start does not read the catalog.
        XCTAssertNil(start.values["catalog"])

        app.openRegionsFromHint()
        let catalog = app.mapStatus
        XCTAssertEqual(catalog.int("catalog"), 1)
        XCTAssertEqual(catalog.int("catalog_error"), 0)
        XCTAssertTrue(app.buttons["region-row-mini"].label.contains("Sylvenstein (Test)"))

        app.loadMini()
        // Now on the iPhone: its row offers hiding, not loading.
        app.buttons["region-row-mini"].tap()
        XCTAssertTrue(app.buttons["region-hide-mini"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["region-load-mini"].exists)
        XCTAssertFalse(app.buttons["region-update-mini"].exists)
        app.closeRegions()

        // The map draws the new region without a restart.
        let drawn = app.waitForStatus("tiles of the new region") { $0.rendered && $0.int("served") > 0 }
        XCTAssertEqual(drawn.int("failed"), 0)
        XCTAssertEqual(drawn.int("bounds"), 1)
        XCTAssertEqual(drawn.values["downloading"], "-")
        XCTAssertFalse(app.staticTexts["no-region-hint"].exists)
    }

    func testDisableHidesRegion() throws {
        let app = try XCUIApplication.sharing(zoom: 14)
        app.openRegionsFromHint()
        app.loadMini()

        app.regionAction("hide", "mini")
        let off = app.waitForStatus("region switched off") { $0.list("regions") == ["mini:0"] && $0.int("bounds") == 0 }
        XCTAssertEqual(off.int("failed"), 0)
        app.closeRegions()

        // The map asks for tiles and gets none.
        let before = app.waitForStatus("map drawn without the region") { $0.rendered }
        XCTAssertFalse(app.staticTexts["no-region-hint"].exists)
        // Planning by hand needs no region.
        app.chooseProfile("Skitour (manuell)")
        app.setWaypoints([(0.3, 0.38), (0.7, 0.45)])
        let planned = app.waitForPlan(waypoints: 2)
        XCTAssertEqual(planned.list("leg_profiles"), ["manual"])
        XCTAssertEqual(planned.int("failed_legs"), 0)
        XCTAssertEqual(planned.int("served"), before.int("served"), "a tile of the switched-off region was drawn")

        app.openTab("maps")
        app.regionAction("hide", "mini")
        app.waitForStatus("region switched on") { $0.list("regions") == ["mini:1"] && $0.int("bounds") == 1 }
        app.closeRegions()
        // The route is still there, computed again, and the tiles are back.
        let on = app.waitForPlan(waypoints: 2)
        XCTAssertGreaterThan(app.waitForStatus("tiles are back") { $0.rendered }.int("served"), before.int("served"))
        XCTAssertEqual(on.int("failed_legs"), 0)
    }

    func testDeleteRegion() throws {
        let app = try XCUIApplication.sharing()
        app.openRegionsFromHint()
        app.loadMini()

        app.buttons["region-row-mini"].swipeLeft()
        app.buttons["Löschen"].tap()
        let alert = app.alerts["Region löschen?"]
        XCTAssertTrue(alert.waitForExistence(timeout: 5))
        // Nothing is deleted before the question is answered.
        XCTAssertEqual(app.mapStatus.list("regions"), ["mini:1"])
        alert.buttons["Löschen"].tap()

        let deleted = app.waitForStatus("region deleted") { $0.list("regions").isEmpty }
        XCTAssertEqual(deleted.int("bounds"), 0)
        // The desktop still offers it.
        app.regionAction("load", "mini")
        app.waitForStatus("mini installed again", timeout: 30) { $0.list("regions") == ["mini:1"] }
        app.buttons["region-row-mini"].tap()
        XCTAssertTrue(app.buttons["region-delete-mini"].waitForExistence(timeout: 5))
        app.buttons["region-delete-mini"].tap()
        let again = app.alerts["Region löschen?"]
        XCTAssertTrue(again.waitForExistence(timeout: 5))
        again.buttons["Löschen"].tap()
        app.waitForStatus("region deleted again") { $0.list("regions").isEmpty }
        app.closeRegions()
        XCTAssertTrue(app.buttons["regions-hint-open"].waitForExistence(timeout: 5))
    }

    /// "Ausblenden" in the open row: the mark says so and the map leaves the region
    /// out; "Einblenden" brings it back.
    func testHideRegionFromExpandedRow() throws {
        let app = try XCUIApplication.sharing(zoom: 14)
        app.openRegionsFromHint()
        app.loadMini()
        let row = app.buttons["region-row-mini"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertFalse(row.label.contains("ausgeblendet"), row.label)

        row.tap()
        let hide = app.buttons["region-hide-mini"]
        XCTAssertTrue(hide.waitForExistence(timeout: 5))
        XCTAssertEqual(hide.label, "Ausblenden")
        hide.tap()
        app.waitForStatus("region hidden") { $0.list("regions") == ["mini:0"] && $0.int("bounds") == 0 }
        expectation(for: NSPredicate(format: "label CONTAINS %@", "ausgeblendet"), evaluatedWith: row)
        waitForExpectations(timeout: 5)

        // The row stays open: once more brings it back.
        XCTAssertEqual(hide.label, "Einblenden")
        hide.tap()
        app.waitForStatus("region shown") { $0.list("regions") == ["mini:1"] && $0.int("bounds") == 1 }
        expectation(for: NSPredicate(format: "NOT (label CONTAINS %@)", "ausgeblendet"), evaluatedWith: row)
        waitForExpectations(timeout: 5)
        XCTAssertEqual(hide.label, "Ausblenden")
    }

    /// The reports of a download redraw the list; another row opened meanwhile
    /// stays open, and "Abbrechen" stops the one that loads.
    func testExpandedRowSurvivesRefresh() throws {
        let app = try XCUIApplication.sharing(slow: true)
        app.openRegionsFromHint()
        let other = app.buttons["region-row-mini-contours"]
        XCTAssertTrue(other.waitForExistence(timeout: 5), "scripts/test.sh offers mini-contours on the slow share")

        app.regionAction("load", "mini")
        app.waitForStatus("mini loads") { $0.values["downloading"] == "mini" }
        other.tap()
        let loadOther = app.buttons["region-load-mini-contours"]
        XCTAssertTrue(loadOther.waitForExistence(timeout: 5))
        app.waitForStatus("a fifth is loaded") { $0.values["downloading"] == "mini" && $0.int("download_pct") >= 20 }
        XCTAssertTrue(loadOther.exists, "the open row stays open while the download reports")
        XCTAssertTrue(app.buttons["region-cancel-mini"].exists)

        app.buttons["region-cancel-mini"].tap()
        let stopped = app.waitForStatus("download stopped") { $0.values["downloading"] == "-" }
        XCTAssertEqual(stopped.list("regions"), [], "mini is not installed")
        XCTAssertTrue(loadOther.exists, "mini-contours is offered as before, its row open")
        XCTAssertFalse(app.buttons["region-cancel-mini"].exists)
        XCTAssertTrue(app.buttons["region-row-mini"].exists)
    }

    /// Review focus 1: a source that does not answer holds up neither the
    /// start nor the map.
    func testDesktopUnreachable() {
        let app = XCUIApplication.sharing(source: "http://127.0.0.1:9/")
        let start = app.mapStatus
        XCTAssertLessThan(start.int("rendered_ms"), 5000)
        XCTAssertNil(start.values["catalog"])

        app.buttons["regions-hint-open"].tap()
        app.waitForStatus("catalog failed") { $0.int("catalog_error") == 1 }

        let message = app.staticTexts["catalog-error"]
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        XCTAssertTrue(message.label.contains("Desktop nicht erreichbar"), message.label)
        XCTAssertTrue(app.buttons["catalog-retry"].exists)
        // The address itself stands under "Verbindungen", one tap away.
        app.openConnectionsFromRegions()
        XCTAssertEqual(app.staticTexts["catalog-source"].label, "http://127.0.0.1:9/")
        XCTAssertFalse(app.staticTexts["pair-status"].exists)
    }

    /// The settings begin with "Konto" and "Verbindungen", in this order.
    func testSettingsStartWithAccountAndConnections() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        app.openSettings()

        let account = app.descendants(matching: .any)["account-entry"]
        let connections = app.descendants(matching: .any)["settings-connections"]
        XCTAssertTrue(account.waitForExistence(timeout: 5))
        XCTAssertTrue(connections.exists)
        XCTAssertLessThan(account.frame.minY, connections.frame.minY)
        // Without a server "Konto" says where to begin.
        XCTAssertTrue(account.label.contains("Zuerst unter Verbindungen den Server eintragen"), account.label)

        connections.tap()
        XCTAssertTrue(app.buttons["pair-scan"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["base-state"].label, "○ nicht verbunden")
        XCTAssertEqual(app.staticTexts["server-state"].label, "○ nicht verbunden")
        XCTAssertTrue(app.buttons["server-type"].exists)
        app.closeSettings()
    }

    /// Review focus 3: a download that was stopped goes on where it was.
    func testInterruptedDownloadResumes() throws {
        let app = try XCUIApplication.sharing(slow: true)
        app.openRegionsFromHint()

        app.regionAction("load", "mini")
        let running = app.waitForStatus("a fifth is loaded") {
            $0.values["downloading"] == "mini" && $0.int("download_pct") >= 20
        }
        XCTAssertEqual(running.int("download_start_pct"), 0)
        app.buttons["region-cancel-mini"].tap()
        let stopped = app.waitForStatus("download stopped") { $0.values["downloading"] == "-" }
        XCTAssertEqual(stopped.list("regions"), [])
        XCTAssertFalse(app.staticTexts["regions-error"].exists, "stopping is not a failure")

        app.regionAction("load", "mini")
        let resumed = app.waitForStatus("download goes on") {
            $0.values["downloading"] == "mini" && $0.values["download_start_pct"] != nil
                || $0.list("regions") == ["mini:1"]
        }
        // Continued, not started over.
        XCTAssertGreaterThanOrEqual(resumed.int("download_start_pct"), 15)
        app.waitForStatus("mini installed", timeout: 30) { $0.list("regions") == ["mini:1"] }
    }

    /// The address typed instead of scanned; the core puts it into shape.
    func testTypedAddress() throws {
        let source = try XCTUnwrap(URL(string: ProcessInfo.processInfo.environment["SHARE_URL"] ?? ""))
        guard let host = source.host, let port = source.port else { throw XCTSkip("SHARE_URL is not set") }
        let app = XCUIApplication.selftest(withMini: false)
        app.waitForStatus("map rendered") { $0.rendered }
        app.buttons["regions-hint-open"].tap()
        // No address yet: nothing to read, nothing offered.
        let empty = app.waitForStatus("list without a catalog") { $0.int("catalog") == 0 }
        XCTAssertEqual(empty.int("catalog_error"), 0)
        XCTAssertTrue(app.staticTexts["regions-no-connection"].exists)

        app.openConnectionsFromRegions()
        XCTAssertFalse(app.staticTexts["catalog-source"].exists)
        app.buttons["source-type"].tap()
        let field = app.alerts.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.typeText("\(host):\(port)")
        app.alerts.buttons["Übernehmen"].tap()

        app.waitForStatus("catalog read") { $0.int("catalog") == 1 && $0.int("catalog_error") == 0 }
        XCTAssertEqual(app.staticTexts["catalog-source"].label, "http://\(host):\(port)/")
        // An address without a pairing: the maps, no sending.
        XCTAssertEqual(
            app.staticTexts["base-state"].label, "◐ nur Karten – zum Senden den QR-Code in Base scannen")
        app.closeSettings()
        // Back in the tab "Karten", which offers it now.
        XCTAssertTrue(app.buttons["region-row-mini"].waitForExistence(timeout: 5))
        app.buttons["region-row-mini"].tap()
        XCTAssertTrue(app.buttons["region-load-mini"].waitForExistence(timeout: 5))
    }

    /// The simulator has no camera: the scanner says so and leaves the way to type.
    func testScannerWithoutCamera() throws {
        #if !targetEnvironment(simulator)
        throw XCTSkip("a device has a camera; the user tries the scanner there")
        #else
        let app = XCUIApplication.selftest(withMini: false)
        app.waitForStatus("map rendered") { $0.rendered }
        app.buttons["regions-hint-open"].tap()
        app.openConnectionsFromRegions()

        app.buttons["pair-scan"].tap()

        let hint = app.staticTexts["scan-unavailable"]
        XCTAssertTrue(hint.waitForExistence(timeout: 5))
        XCTAssertTrue(hint.label.contains("Adresse eingeben"), hint.label)
        app.buttons["scan-cancel"].tap()
        XCTAssertTrue(app.buttons["source-type"].waitForExistence(timeout: 5))
        #endif
    }
}
