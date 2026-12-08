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

    /// Draws the sheet all the way up and opens the tab `id` (`routes`, `tours`, `maps`, `settings`).
    func openTab(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        raiseSheet(to: .full, file: file, line: line)
        let tab = buttons["tab-\(id)"]
        XCTAssertTrue(tab.waitForExistence(timeout: 5), "tab \(id)", file: file, line: line)
        tab.tap()
    }

    /// Opens the page `id` of the settings (`settings-<id>`), from the tab "Einstellungen".
    func openSettingsPage(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        openTab("settings", file: file, line: line)
        let page = descendants(matching: .any)["settings-\(id)"]
        XCTAssertTrue(page.waitForExistence(timeout: 5), "settings page \(id)", file: file, line: line)
        page.tap()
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

    /// TEMPORARY until task 6 of the UI round: the controls the map lost (Sommer/Winter,
    /// Hell/Dunkel, the sliders, the switches of the "…" menu, "Konto und Verbindungen") are
    /// the content of the tab "Einstellungen". Opens it and scrolls down to them.
    func showTemporarySettings(file: StaticString = #filePath, line: UInt = #line) {
        openTab("settings", file: file, line: line)
        let last = buttons["open-settings"]
        for _ in 0..<10 where !(last.exists && last.isHittable) {
            let from = point(x: 0.5, y: 0.8)
            from.press(forDuration: 0.05, thenDragTo: point(x: 0.5, y: 0.3))
        }
        XCTAssertTrue(last.exists && last.isHittable, "the temporary settings at the end of the sheet", file: file, line: line)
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

    /// A place on the screen, in shares of its width and height.
    private func point(x: Double, y: Double) -> XCUICoordinate {
        coordinate(withNormalizedOffset: CGVector(dx: x, dy: y))
    }
}
