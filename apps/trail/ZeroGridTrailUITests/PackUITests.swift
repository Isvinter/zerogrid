import XCTest

/// Places in the upper half of the map, below the bars and clear of the sheet at its middle step.
private let packPlaces: [(Double, Double)] = [(0.3, 0.31), (0.7, 0.34)]

final class PackUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// An account without gear: the tab explains what comes first and leads there;
    /// a module cannot be added before a piece of gear.
    func testEmptyTabLeadsToTheGear() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }

        app.openTab("pack")
        XCTAssertTrue(app.staticTexts["pack-intro"].waitForExistence(timeout: 10))
        app.buttons["pack-open-lists"].tap()
        XCTAssertTrue(app.staticTexts["pack-lists-empty"].waitForExistence(timeout: 5))
        app.buttons["pack-lists-done"].tap()
        XCTAssertTrue(app.buttons["pack-lists-done"].waitForNonExistence(timeout: 5))

        app.buttons["pack-open-modules"].tap()
        let add = app.buttons["module-add"]
        XCTAssertTrue(add.waitForExistence(timeout: 5))
        XCTAssertFalse(add.isEnabled, "no module without gear")
        XCTAssertTrue(app.staticTexts["module-need-gear"].exists)
        app.buttons["modules-done"].tap()
        XCTAssertTrue(app.buttons["modules-done"].waitForNonExistence(timeout: 5))

        app.buttons["pack-open-gear"].tap()
        XCTAssertTrue(app.staticTexts["gear-empty"].waitForExistence(timeout: 5))
        app.buttons["gear-done"].tap()
        XCTAssertTrue(app.buttons["gear-done"].waitForNonExistence(timeout: 5))
    }

    /// The weight is checked as in Base, and the text stands at the field.
    func testGearWithAnInvalidWeight() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }
        app.openTab("pack")
        app.openGearPage()

        app.buttons["gear-add"].tap()
        app.type("Helm", into: "gear-name")
        // Ten digits: refused before the core is asked.
        app.type("1234567890", into: "gear-weight")
        app.buttons["gear-save"].tap()
        let error = app.staticTexts["gear-error"]
        XCTAssertTrue(error.waitForExistence(timeout: 5))
        XCTAssertEqual(error.label, "Das Gewicht muss zwischen 1 g und 100 kg liegen.")

        // 0 g: refused by the core, the same text at the same field.
        app.type("0", into: "gear-weight", replacing: 10)
        app.buttons["gear-save"].tap()
        XCTAssertTrue(error.waitForExistence(timeout: 5))
        XCTAssertEqual(error.label, "Das Gewicht muss zwischen 1 g und 100 kg liegen.")
        XCTAssertTrue(app.buttons["gear-save"].exists, "the form stays open")

        app.type("310", into: "gear-weight", replacing: 1)
        app.buttons["gear-save"].tap()
        XCTAssertTrue(app.buttons["gear-save"].waitForNonExistence(timeout: 5))
        let row = app.buttons["gear-row-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Helm"), row.label)
        XCTAssertTrue(row.label.contains("310 g"), row.label)
    }

    /// Gear and a module, then the packing list of a saved route, opened from "Routen":
    /// a sport, ticking, striking and bringing back, adding, resetting the ticks, and
    /// the state in the tab; at last the list is removed.
    func testPackingListOfARoute() {
        let app = XCUIApplication.planning()
        app.openTab("pack")
        app.openGearPage()
        app.addGear("Helm", weight: "310")
        app.addGear("Pumpe", weight: "")
        app.addGear("Zelt", weight: "1800")
        app.buttons["gear-done"].tap()
        XCTAssertTrue(app.buttons["gear-done"].waitForNonExistence(timeout: 5))

        // "MTB": comes along on MTB tours, with the helmet and the pump.
        app.buttons["pack-open-modules"].tap()
        let add = app.buttons["module-add"]
        XCTAssertTrue(add.waitForExistence(timeout: 5))
        XCTAssertTrue(add.isEnabled)
        add.tap()
        app.type("MTB", into: "module-name")
        app.dismissKeyboard()
        // No condition yet: the hint stands below "nur von Hand anhaken".
        let always = app.staticTexts["module-always"]
        app.reveal(always)
        let mtbSport = app.switches["module-sport-mtb"]
        app.reveal(mtbSport, towardTop: true)
        app.flip(mtbSport)
        XCTAssertEqual(mtbSport.value as? String, "1", "MTB is a condition now")
        app.reveal(app.switches["module-manual"])
        XCTAssertFalse(always.exists, "a condition: not in every list")
        app.pickInModule("Helm")
        app.pickInModule("Pumpe")
        app.buttons["module-save"].tap()
        XCTAssertTrue(app.buttons["module-save"].waitForNonExistence(timeout: 5))
        let module = app.buttons["module-row-1"]
        XCTAssertTrue(module.waitForExistence(timeout: 5))
        XCTAssertTrue(module.label.contains("MTB · 2 Gegenstände · 310 g"), module.label)
        XCTAssertTrue(module.label.contains("ohne: Pumpe"), module.label)
        app.buttons["modules-done"].tap()
        XCTAssertTrue(app.buttons["modules-done"].waitForNonExistence(timeout: 5))
        // The tab counts it.
        app.waitForLabel(app.buttons["pack-open-modules"], endingWith: ", 1")

        // A route, planned and saved as in the tests of the routes.
        app.lowerSheet()
        app.setWaypoints(packPlaces)
        app.waitForPlan(waypoints: 2)
        app.pullSheet(by: -250)
        app.saveRoute()
        app.waitForStatus("route saved") { $0.int("routes") == 1 }

        // "Packliste" at the route.
        app.openTab("routes")
        app.buttons["route-row-1"].tap()
        let open = app.buttons["route-pack-1"]
        XCTAssertTrue(open.waitForExistence(timeout: 5))
        open.tap()
        XCTAssertTrue(app.buttons["pack-done"].waitForExistence(timeout: 5))
        // Drawn by hand ("Skitour (manuell)" is the profile `manual`): the route brings no sport.
        let mtb = app.buttons["pack-sport-mtb"]
        XCTAssertTrue(mtb.waitForExistence(timeout: 10))
        XCTAssertFalse(mtb.isSelected)
        XCTAssertNotEqual(mtb.value as? String, "von der Route")
        XCTAssertFalse(app.buttons["pack-sport-ski_tour"].isSelected)
        XCTAssertTrue(app.staticTexts["pack-empty"].exists, "no module applies yet")
        XCTAssertFalse(app.buttons["pack-delete"].exists, "nothing stored before the first change")

        // MTB on: the module comes along with its two pieces.
        mtb.tap()
        let items = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pack-item-'"))
        app.waitForCount(items, 2)
        XCTAssertTrue(mtb.isSelected)
        let progress = app.staticTexts["pack-progress"]
        app.waitForLabel(progress, "0 von 2 gepackt")
        XCTAssertTrue(app.staticTexts["pack-weight"].label.contains("310 g"), app.staticTexts["pack-weight"].label)
        XCTAssertEqual(app.staticTexts["pack-missing"].label, "ohne: Pumpe")
        XCTAssertFalse(app.buttons["pack-reset"].isEnabled, "nothing ticked")

        // Ticking.
        let helmet = app.packItem("Helm")
        helmet.tap()
        app.waitForLabel(progress, "1 von 2 gepackt")
        XCTAssertTrue(helmet.isSelected)

        // Striking the pump and bringing it back.
        let pump = app.packItem("Pumpe")
        let pumpId = String(pump.identifier.dropFirst("pack-item-".count))
        pump.swipeLeft()
        // Swipe actions are UIKit's contextual actions: found by their label, not by an identifier.
        let strike = app.buttons["Streichen"]
        XCTAssertTrue(strike.waitForExistence(timeout: 5))
        strike.tap()
        app.waitForCount(items, 1)
        app.waitForLabel(progress, "1 von 1 gepackt")
        // Below "Gegenstand hinzufügen": the list makes no cell for it until it is scrolled in.
        let removed = app.buttons["pack-removed-toggle"]
        app.reveal(removed)
        XCTAssertTrue(removed.label.contains("Gestrichene zeigen (1)"), removed.label)
        removed.tap()
        let restore = app.buttons["pack-restore-\(pumpId)"]
        app.reveal(restore)
        restore.tap()
        app.waitForCount(items, 2)
        app.waitForLabel(progress, "1 von 2 gepackt")

        // Adding the tent twice by hand.
        let addItem = app.buttons["pack-add"]
        app.revealInSheet(addItem)
        addItem.tap()
        let count = app.textFields["pack-add-count"]
        XCTAssertTrue(count.waitForExistence(timeout: 5))
        app.type("2", into: "pack-add-count", replacing: 1)
        app.dismissKeyboard()
        let tent = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'pack-add-' AND label CONTAINS 'Zelt'")
        ).firstMatch
        app.reveal(tent)
        tent.tap()
        // Added: the tent is no longer offered.
        XCTAssertTrue(tent.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["pack-add-none"].waitForExistence(timeout: 5))
        app.buttons["pack-add-close"].tap()
        XCTAssertTrue(app.buttons["pack-add-close"].waitForNonExistence(timeout: 5))
        app.waitForCount(items, 3)
        app.waitForLabel(progress, "1 von 3 gepackt")
        let tentRow = app.packItem("Zelt")
        XCTAssertTrue(tentRow.label.contains("2 × Zelt"), tentRow.label)
        XCTAssertTrue(tentRow.label.contains("von Hand"), tentRow.label)
        XCTAssertTrue(tentRow.label.contains("3,6 kg"), tentRow.label)

        // "Haken zurücksetzen", after the question.
        let reset = app.buttons["pack-reset"]
        app.revealInSheet(reset)
        reset.tap()
        // iOS 27 nests the button of a confirmation dialog in a second one with the same identifier.
        let confirmReset = app.buttons["pack-reset-confirm"].firstMatch
        XCTAssertTrue(confirmReset.waitForExistence(timeout: 5))
        confirmReset.tap()
        app.waitForLabel(progress, "0 von 3 gepackt")

        // The tab shows the state of the stored list.
        app.buttons["pack-done"].tap()
        XCTAssertTrue(app.buttons["pack-done"].waitForNonExistence(timeout: 5))
        app.openTab("pack")
        let openLists = app.buttons["pack-open-lists"]
        XCTAssertTrue(openLists.waitForExistence(timeout: 5))
        app.waitForLabel(openLists, endingWith: ", 1")
        openLists.tap()
        let summary = app.buttons["pack-list-1"]
        XCTAssertTrue(summary.waitForExistence(timeout: 5))
        app.waitForLabel(summary, containing: "0 von 3")

        // Ticked from the row on the page, then closed: back on "Packlisten".
        summary.tap()
        XCTAssertTrue(app.buttons["pack-done"].waitForExistence(timeout: 5))
        app.packItem("Helm").tap()
        app.waitForLabel(progress, "1 von 3 gepackt")
        app.buttons["pack-done"].tap()
        XCTAssertTrue(app.buttons["pack-done"].waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["pack-lists-done"].waitForExistence(timeout: 5))
        app.waitForLabel(summary, containing: "1 von 3")

        // Removed: the page has no list again.
        summary.tap()
        XCTAssertTrue(app.buttons["pack-done"].waitForExistence(timeout: 5))
        let delete = app.buttons["pack-delete"]
        app.revealInSheet(delete)
        delete.tap()
        // iOS 27 nests the button of a confirmation dialog in a second one with the same identifier.
        let confirmDelete = app.buttons["pack-delete-confirm"].firstMatch
        XCTAssertTrue(confirmDelete.waitForExistence(timeout: 5))
        confirmDelete.tap()
        // The page shows the list the route has without its stored one: MTB off again.
        XCTAssertTrue(delete.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["pack-empty"].waitForExistence(timeout: 5))
        app.buttons["pack-done"].tap()
        XCTAssertTrue(app.staticTexts["pack-lists-empty"].waitForExistence(timeout: 5))
        app.buttons["pack-lists-done"].tap()
        XCTAssertTrue(app.buttons["pack-lists-done"].waitForNonExistence(timeout: 5))
    }
}

private extension XCUIApplication {
    /// Opens "Ausrüstung" from the tab "Packen".
    func openGearPage(file: StaticString = #filePath, line: UInt = #line) {
        let open = buttons["pack-open-gear"]
        XCTAssertTrue(open.waitForExistence(timeout: 5), "Ausrüstung", file: file, line: line)
        open.tap()
        XCTAssertTrue(buttons["gear-done"].waitForExistence(timeout: 5), "Fertig", file: file, line: line)
    }

    /// Adds a piece of gear on the page "Ausrüstung"; `weight` empty for none.
    func addGear(_ name: String, weight: String, file: StaticString = #filePath, line: UInt = #line) {
        buttons["gear-add"].tap()
        type(name, into: "gear-name", file: file, line: line)
        if !weight.isEmpty { type(weight, into: "gear-weight", file: file, line: line) }
        buttons["gear-save"].tap()
        XCTAssertTrue(buttons["gear-save"].waitForNonExistence(timeout: 5), "saved \(name)", file: file, line: line)
    }

    /// Types into the text field `id`, after deleting `replacing` characters. The tap
    /// goes to the right end of the field, so that the cursor stands behind the text
    /// also in a field aligned to the right (at 97 % a tap fell on the left half of a
    /// single right-aligned "0" and put the cursor before it).
    func type(
        _ text: String, into id: String, replacing: Int = 0, file: StaticString = #filePath, line: UInt = #line
    ) {
        let field = textFields[id]
        XCTAssertTrue(field.waitForExistence(timeout: 5), id, file: file, line: line)
        field.coordinate(withNormalizedOffset: CGVector(dx: 0.995, dy: 0.5)).tap()
        if replacing > 0 {
            field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: replacing))
        }
        field.typeText(text)
    }

    /// Lets the keyboard go, if it is up: a short drag in the list (the forms dismiss the
    /// keyboard when their list is scrolled). A text field's keyboard covers the lower half.
    /// Upward, so that a list standing at its top does not pull its sheet down.
    func dismissKeyboard(file: StaticString = #filePath, line: UInt = #line) {
        guard keyboards.firstMatch.exists else { return }
        coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4))
            .press(forDuration: 0.05, thenDragTo: coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.32)))
        XCTAssertTrue(keyboards.firstMatch.waitForNonExistence(timeout: 5), "keyboard gone", file: file, line: line)
    }

    /// Scrolls the page in front until `element` exists and stands on the screen: a list
    /// makes no cells for rows outside its visible part. Toward the end of the list, or
    /// back toward its top.
    func reveal(
        _ element: XCUIElement, towardTop: Bool = false, file: StaticString = #filePath, line: UInt = #line
    ) {
        let onScreen = { element.exists && self.frame.contains(element.frame) && element.isHittable }
        let (from, to) = towardTop ? (0.45, 0.7) : (0.7, 0.45)
        for _ in 0..<8 where !onScreen() {
            coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: from))
                .press(forDuration: 0.05, thenDragTo: coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: to)))
        }
        XCTAssertTrue(onScreen(), "\(element) on the screen", file: file, line: line)
    }

    /// Ticks the piece `name` in the form of a module.
    func pickInModule(_ name: String, file: StaticString = #filePath, line: UInt = #line) {
        let pick = buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'module-pick-' AND label == %@", name)
        ).firstMatch
        dismissKeyboard(file: file, line: line)
        reveal(pick, file: file, line: line)
        pick.tap()
        XCTAssertTrue(pick.isSelected, "picked \(name)", file: file, line: line)
    }

    /// The row of the packing list whose title holds `name`.
    func packItem(_ name: String, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let row = buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'pack-item-' AND label CONTAINS %@", name)
        ).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 5), "item \(name)", file: file, line: line)
        return row
    }

    /// Waits until `query` finds `count` elements.
    func waitForCount(
        _ query: XCUIElementQuery, _ count: Int, file: StaticString = #filePath, line: UInt = #line
    ) {
        let end = Date().addingTimeInterval(10)
        while query.count != count && Date() < end {
            Thread.sleep(forTimeInterval: 0.2)
        }
        XCTAssertEqual(query.count, count, file: file, line: line)
    }

    /// Waits until the label of `element` is `text`.
    func waitForLabel(_ element: XCUIElement, _ text: String, file: StaticString = #filePath, line: UInt = #line) {
        wait(element, NSPredicate(format: "label == %@", text), text, file: file, line: line)
    }

    /// Waits until the label of `element` holds `text`.
    func waitForLabel(
        _ element: XCUIElement, containing text: String, file: StaticString = #filePath, line: UInt = #line
    ) {
        wait(element, NSPredicate(format: "label CONTAINS %@", text), text, file: file, line: line)
    }

    /// Waits until the label of `element` ends with `text`: a row reads "Name, value".
    func waitForLabel(
        _ element: XCUIElement, endingWith text: String, file: StaticString = #filePath, line: UInt = #line
    ) {
        wait(element, NSPredicate(format: "label ENDSWITH %@", text), text, file: file, line: line)
    }

    private func wait(
        _ element: XCUIElement, _ predicate: NSPredicate, _ text: String, file: StaticString, line: UInt
    ) {
        let found = XCTWaiter().wait(
            for: [XCTNSPredicateExpectation(predicate: predicate, object: element)], timeout: 10)
        XCTAssertEqual(
            found, .completed, "\(text): \(element.exists ? element.label : "-")", file: file, line: line)
    }
}
