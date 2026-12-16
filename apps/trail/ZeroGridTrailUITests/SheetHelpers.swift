import XCTest

/// The steps of the sheet, as `sheet-step` and the status `sheet=` name them.
enum SheetStepName: String {
    case collapsed, half, full
}

extension XCUIApplication {
    /// The invisible element at the upper edge of the sheet that tells its step.
    var sheetMarker: XCUIElement { otherElements["sheet-step"] }

    /// Draws the sheet up to `step` by its grabber and waits until it stands there.
    func raiseSheet(to step: SheetStepName, file: StaticString = #filePath, line: UInt = #line) {
        moveSheet(to: step, file: file, line: line)
    }

    /// Lowers the sheet to its lower step.
    func lowerSheet(file: StaticString = #filePath, line: UInt = #line) {
        moveSheet(to: .collapsed, file: file, line: line)
    }

    /// Draws the sheet all the way up and opens the tab `id` (`routes`, `tours`, `maps`, `pack`, `settings`).
    func openTab(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        raiseSheet(to: .full, file: file, line: line)
        let tab = buttons["tab-\(id)"]
        XCTAssertTrue(tab.waitForExistence(timeout: 5), "tab \(id)", file: file, line: line)
        tab.tap()
    }

    /// Opens the page "Statistik" from the tab "Touren".
    func openStatistics(file: StaticString = #filePath, line: UInt = #line) {
        openTab("tours", file: file, line: line)
        let open = buttons["stats-open"]
        XCTAssertTrue(open.waitForExistence(timeout: 5), "Statistik", file: file, line: line)
        open.tap()
        XCTAssertTrue(buttons["stats-done"].waitForExistence(timeout: 5), "Fertig", file: file, line: line)
    }

    /// Opens the page `id` of the settings (`settings-<id>`), from the tab "Einstellungen".
    func openSettingsPage(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        openTab("settings", file: file, line: line)
        let page = descendants(matching: .any)["settings-\(id)"]
        // A page left open shows again with the tab; first back to the overview.
        if !page.waitForExistence(timeout: 2) { settingsBack(file: file, line: line) }
        XCTAssertTrue(page.waitForExistence(timeout: 5), "settings page \(id)", file: file, line: line)
        page.tap()
    }

    /// "‹ Einstellungen": from a page of the settings back to their overview.
    func settingsBack(file: StaticString = #filePath, line: UInt = #line) {
        let back = navigationBars.buttons["Einstellungen"]
        XCTAssertTrue(back.waitForExistence(timeout: 5), "‹ Einstellungen", file: file, line: line)
        back.tap()
    }

    /// Scrolls the content of the raised sheet up until `element` stands on the screen.
    func revealInSheet(_ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        let onScreen = { element.exists && self.frame.contains(element.frame) }
        for _ in 0..<6 where !onScreen() {
            coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.75))
                .press(forDuration: 0.05, thenDragTo: coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.45)))
        }
        XCTAssertTrue(onScreen(), "\(element) on the screen", file: file, line: line)
    }

    /// Flips a toggle by its switch, at the right end of the row: a tap on the
    /// middle of a row in a list hits its label, which does nothing.
    func flip(_ toggle: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(toggle.waitForExistence(timeout: 5), "\(toggle)", file: file, line: line)
        toggle.coordinate(withNormalizedOffset: CGVector(dx: 0.93, dy: 0.5)).tap()
    }

    /// Taps `id` (`base-winter`, `look-dark`, …) on the page "Kartendarstellung", opening it
    /// first if needed, and lowers the sheet, so that the map shows.
    func tapMapLook(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let button = buttons[id]
        if !(button.exists && button.isHittable) { openSettingsPage("mapLook", file: file, line: line) }
        XCTAssertTrue(button.waitForExistence(timeout: 5), id, file: file, line: line)
        button.tap()
        lowerSheet(file: file, line: line)
    }

    /// Turns "Wegpunkte setzen" on or off by the switch on the map, only if it is not so
    /// already, and waits until the map has that mode. The switch must be on the screen.
    func setWaypointMode(_ on: Bool, file: StaticString = #filePath, line: UInt = #line) {
        let toggle = buttons["waypoint-toggle"]
        XCTAssertTrue(toggle.waitForExistence(timeout: 5), "Wegpunkte setzen", file: file, line: line)
        if toggle.value as? String != (on ? "an" : "aus") { toggle.tap() }
        let mode = on ? "waypoints" : "sections"
        waitForStatus("mode \(mode)", file: file, line: line) { $0.values["mode"] == mode }
    }

    /// Opens the row of route `n` in the tab "Routen" and taps "Laden"; the sheet goes down.
    func loadRoute(_ n: Int, file: StaticString = #filePath, line: UInt = #line) {
        openTab("routes", file: file, line: line)
        let load = buttons["route-load-\(n)"]
        if !load.exists {
            let row = buttons["route-row-\(n)"]
            XCTAssertTrue(row.waitForExistence(timeout: 5), "route \(n)", file: file, line: line)
            row.tap()
        }
        XCTAssertTrue(load.waitForExistence(timeout: 5), "Laden of route \(n)", file: file, line: line)
        load.tap()
    }

    /// Opens the row of tour `n` in the tab "Touren", taps "Ansehen" and waits for the tour.
    func openTour(_ n: Int, file: StaticString = #filePath, line: UInt = #line) {
        openTab("tours", file: file, line: line)
        let open = buttons["track-open-\(n)"]
        if !open.exists {
            let row = buttons["track-row-\(n)"]
            XCTAssertTrue(row.waitForExistence(timeout: 5), "tour \(n)", file: file, line: line)
            row.tap()
        }
        XCTAssertTrue(open.waitForExistence(timeout: 5), "Ansehen of tour \(n)", file: file, line: line)
        open.tap()
        XCTAssertTrue(staticTexts["track-title"].waitForExistence(timeout: 5), file: file, line: line)
    }

    private func moveSheet(to step: SheetStepName, file: StaticString, line: UInt) {
        for _ in 0..<2 {
            if sheetMarker.value as? String == step.rawValue { return }
            dragSheet(to: step)
            if waitForSheetStep(step, timeout: 3) { return }
        }
        XCTFail("the sheet did not reach \(step.rawValue): \(sheetMarker.value as? String ?? "-")", file: file, line: line)
    }

    /// Drags the grabber, just below the upper edge of the sheet, to where `step` has its edge.
    private func dragSheet(to step: SheetStepName) {
        let top = sheetMarker.frame.minY
        let height = frame.height
        let target: CGFloat
        switch step {
        case .collapsed: target = height - 40
        case .half: target = height * 0.5
        case .full: target = height * 0.08
        }
        let origin = coordinate(withNormalizedOffset: .zero)
        let grip = origin.withOffset(CGVector(dx: frame.width / 2, dy: top + 8))
        grip.press(forDuration: 0.1, thenDragTo: origin.withOffset(CGVector(dx: frame.width / 2, dy: target)))
    }

    private func waitForSheetStep(_ step: SheetStepName, timeout: TimeInterval) -> Bool {
        let expectation = XCTNSPredicateExpectation(
            predicate: NSPredicate(format: "value == %@", step.rawValue), object: sheetMarker)
        return XCTWaiter().wait(for: [expectation], timeout: timeout) == .completed
    }
}
