import XCTest

/// Places in the upper half of the map, below the bars and clear of the sheet at its middle step.
private let upper: [(Double, Double)] = [(0.3, 0.31), (0.7, 0.34), (0.5, 0.44), (0.2, 0.42)]

extension XCUIApplication {
    /// Presses "Speichern" or "Als neue Route speichern" in the sheet, which
    /// must be pulled up, and confirms the name the dialog proposes.
    func saveRoute(asNew: Bool = false) {
        buttons[asNew ? "route-save-new" : "route-save"].tap()
        alerts.buttons["Speichern"].tap()
    }

    /// Shows the saved routes: the tab "Routen" at the top step.
    func showSavedRoutes(file: StaticString = #filePath, line: UInt = #line) {
        openTab("routes", file: file, line: line)
        XCTAssertTrue(buttons["route-row-1"].waitForExistence(timeout: 5), file: file, line: line)
    }
}

final class RoutesUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// Two waypoints, the sheet at its middle step, the route saved once.
    private func appWithSavedRoute(points: Int = 2) -> (XCUIApplication, MapStatus) {
        let app = XCUIApplication.planning()
        app.setWaypoints(Array(upper.prefix(points)))
        app.waitForPlan(waypoints: points)
        app.pullSheet(by: -250)
        app.saveRoute()
        let saved = app.waitForStatus("route saved") { $0.int("routes") == 1 && $0.values["route_id"] != "-" }
        return (app, saved)
    }

    /// At the middle step a swipe in the sheet scrolls down to "Speichern"; the sheet stays
    /// there instead of growing to the tabs (found on the iPhone, 2026-12-10).
    func testSaveButtonsReachableAtHalfStep() {
        let app = XCUIApplication.planning()
        app.setWaypoints(Array(upper.prefix(2)))
        app.waitForPlan(waypoints: 2)
        app.raiseSheet(to: .half)
        let save = app.buttons["route-save"]
        let onScreen = { save.exists && app.frame.contains(save.frame) }
        XCTAssertFalse(onScreen(), "below the visible part of the sheet at first")
        for _ in 0..<4 where !onScreen() {
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9))
                .press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.65)))
        }
        XCTAssertEqual(app.sheetMarker.value as? String, "half")
        XCTAssertTrue(onScreen())
        XCTAssertTrue(save.isHittable)
    }

    func testSaveTwiceKeepsOneRoute() {
        let (app, first) = appWithSavedRoute()
        XCTAssertTrue(app.staticTexts["plan-notice"].label.contains("Route gespeichert"))

        app.place(upper[2].0, upper[2].1).tap()
        app.waitForPlan(waypoints: 3)
        app.saveRoute()

        let second = app.waitForStatus("saved again") { $0.int("route_rev") == first.int("route_rev") + 1 }
        XCTAssertEqual(second.int("routes"), 1)
        XCTAssertEqual(second.values["route_id"], first.values["route_id"])
    }

    func testSaveAsNew() {
        let (app, first) = appWithSavedRoute()

        app.saveRoute(asNew: true)

        let second = app.waitForStatus("second route") { $0.int("routes") == 2 }
        XCTAssertNotEqual(second.values["route_id"], first.values["route_id"])
        // "Save" overwrites the new one from now on.
        app.saveRoute()
        let third = app.waitForStatus("new route saved again") { $0.int("route_rev") == second.int("route_rev") + 1 }
        XCTAssertEqual(third.int("routes"), 2)
        XCTAssertEqual(third.values["route_id"], second.values["route_id"])
    }

    /// Undo below two points keeps the saved route; "Leeren" lets go of it.
    func testUndoKeepsRouteAndClearStartsNew() {
        let (app, first) = appWithSavedRoute()

        app.buttons["plan-undo"].tap()
        app.waitForPlan(waypoints: 1)
        app.place(upper[2].0, upper[2].1).tap()
        app.waitForPlan(waypoints: 2)
        app.saveRoute()
        let again = app.waitForStatus("same route saved again") { $0.int("route_rev") == first.int("route_rev") + 1 }
        XCTAssertEqual(again.int("routes"), 1)
        XCTAssertEqual(again.values["route_id"], first.values["route_id"])

        app.buttons["plan-clear"].tap()
        XCTAssertEqual(app.waitForPlan(waypoints: 0).values["route_id"], "-")
        app.setWaypoints(Array(upper.prefix(2)))
        app.waitForPlan(waypoints: 2)
        app.saveRoute()
        let new = app.waitForStatus("a new route") { $0.int("routes") == 2 }
        XCTAssertNotEqual(new.values["route_id"], first.values["route_id"])
    }

    /// Undo to the last point lets go of the saved route as "Leeren" does: without waypoints
    /// "Leeren" is not offered, and the route would stay loaded with its pack list (iPhone, 2026-12-21).
    func testUndoToNothingLetsGoOfTheRoute() {
        let (app, saved) = appWithSavedRoute()
        XCTAssertNotEqual(saved.values["route_id"], "-")

        app.buttons["plan-undo"].tap()
        app.waitForPlan(waypoints: 1)
        app.buttons["plan-undo"].tap()
        XCTAssertEqual(app.waitForPlan(waypoints: 0).values["route_id"], "-")
        XCTAssertEqual(app.mapStatus.int("routes"), 1, "the saved route stays in the list")
    }

    func testLoadReplanSave() {
        let (app, first) = appWithSavedRoute(points: 3)
        app.buttons["plan-clear"].tap()
        app.waitForPlan(waypoints: 0)

        app.loadRoute(1)

        let loaded = app.waitForStatus("route loaded") {
            $0.int("waypoints") == 3 && $0.list("route_colors").count == 2 && $0.int("planning") == 0
        }
        XCTAssertEqual(loaded.values["route_id"], first.values["route_id"])
        XCTAssertEqual(loaded.int("distance_m"), first.int("distance_m"))
        XCTAssertEqual(loaded.list("leg_profiles"), ["manual", "manual"])
        XCTAssertEqual(loaded.int("picking"), 1, "loading leaves the mode as it is")

        // The sheet went down and the map shows the route: add a point and save.
        app.place(0.55, 0.29).tap()
        let longer = app.waitForPlan(waypoints: 4)
        XCTAssertGreaterThan(longer.int("distance_m"), loaded.int("distance_m"))
        app.pullSheet(by: -250)
        app.saveRoute()

        let saved = app.waitForStatus("loaded route overwritten") { $0.int("route_rev") == first.int("route_rev") + 1 }
        XCTAssertEqual(saved.int("routes"), 1)
        XCTAssertEqual(saved.values["route_id"], first.values["route_id"])
    }

    /// Review focus 3: deleting the loaded route and saving again stores a new one.
    func testRenameAndDelete() {
        let (app, first) = appWithSavedRoute()
        app.showSavedRoutes()
        let row = app.buttons["route-row-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Skitour (manuell)"), row.label)

        row.swipeLeft()
        app.buttons["Umbenennen"].tap()
        let field = app.alerts.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.typeText(" Abend")
        app.alerts.buttons["Umbenennen"].tap()
        let renamed = NSPredicate(format: "label CONTAINS %@", "Abend")
        expectation(for: renamed, evaluatedWith: row)
        waitForExpectations(timeout: 5)
        XCTAssertEqual(app.mapStatus.values["route_id"], first.values["route_id"])

        row.swipeLeft()
        app.buttons["Löschen"].tap()
        let deleted = app.waitForStatus("route deleted") { $0.int("routes") == 0 }
        XCTAssertEqual(deleted.values["route_id"], "-")
        XCTAssertEqual(deleted.int("waypoints"), 2)

        // "Speichern" stands in "Route", at the half step.
        app.raiseSheet(to: .half)
        app.saveRoute()
        let new = app.waitForStatus("saved as a new route") { $0.int("routes") == 1 }
        XCTAssertNotEqual(new.values["route_id"], first.values["route_id"])
        XCTAssertNotEqual(new.values["route_id"], "-")
    }

    /// A tap on the row opens it and loads nothing; "Laden" loads and lowers the sheet.
    func testRouteRowExpandsBeforeLoading() {
        let (app, first) = appWithSavedRoute()
        app.buttons["plan-clear"].tap()
        app.waitForPlan(waypoints: 0)
        let totals = app.staticTexts["plan-totals"]
        let empty = totals.label

        app.openTab("routes")
        let row = app.buttons["route-row-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        row.tap()
        let load = app.buttons["route-load-1"]
        XCTAssertTrue(load.waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["route-rename-1"].exists)
        XCTAssertTrue(app.buttons["route-delete-1"].exists)
        // The top step has no totals; the status tells that nothing was loaded.
        XCTAssertEqual(app.mapStatus.int("waypoints"), 0, "a tap on the row loads nothing")
        XCTAssertEqual(app.sheetMarker.value as? String, "full")

        load.tap()
        let loaded = app.waitForStatus("route loaded") { $0.int("waypoints") == 2 && $0.int("planning") == 0 }
        XCTAssertEqual(loaded.values["route_id"], first.values["route_id"])
        expectation(for: NSPredicate(format: "value == %@", "collapsed"), evaluatedWith: app.sheetMarker)
        waitForExpectations(timeout: 5)
        XCTAssertNotEqual(totals.label, empty)
    }
}
