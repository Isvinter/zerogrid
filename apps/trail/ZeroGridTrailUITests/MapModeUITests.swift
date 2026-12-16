import XCTest

/// The switch "Wegpunkte setzen", and sections chosen on the map.
final class MapModeUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// On the map and off after the start, during a recording and with a track open.
    func testSwitchIsAlwaysVisible() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        let toggle = app.buttons["waypoint-toggle"]
        XCTAssertTrue(toggle.isHittable)
        XCTAssertEqual(toggle.value as? String, "aus")
        XCTAssertEqual(toggle.label, "Wegpunkte setzen")
        XCTAssertEqual(app.mapStatus.values["mode"], "sections")

        app.recordWalk()
        app.lowerSheet()
        XCTAssertTrue(toggle.isHittable)
        XCTAssertEqual(toggle.value as? String, "aus")

        // All the way up the sheet covers the map: the switch goes, and comes back below.
        app.raiseSheet(to: .full)
        XCTAssertFalse(toggle.exists)
        app.lowerSheet()
        XCTAssertTrue(toggle.waitForExistence(timeout: 5))

        app.openTour(1)
        XCTAssertTrue(toggle.isHittable)
        XCTAssertEqual(toggle.value as? String, "aus")
        app.setWaypointMode(true)
        XCTAssertEqual(toggle.value as? String, "an")
    }

    /// Review focus 2: right after the start, with the switch never touched, neither taps
    /// nor a drag set a waypoint.
    func testTapsSetNothingWhileOff() {
        let app = XCUIApplication.planning()
        for (x, y) in [(0.3, 0.38), (0.7, 0.45), (0.5, 0.6), (0.25, 0.55), (0.75, 0.62)] {
            app.place(x, y).tap()
        }
        app.place(0.5, 0.5).press(forDuration: 0.1, thenDragTo: app.place(0.4, 0.35))

        Thread.sleep(forTimeInterval: 1)
        let status = app.mapStatus
        XCTAssertEqual(status.int("waypoints"), 0)
        XCTAssertEqual(status.values["mode"], "sections")
    }

    /// With the switch off a finger on a waypoint moves the map, not the point; a tap on it
    /// still opens its menu.
    func testWaypointStaysWhileOff() {
        let app = XCUIApplication.planning()
        app.setWaypoints([(0.4, 0.4)])
        app.waitForStatus("one waypoint") { $0.int("waypoints") == 1 }
        app.setWaypointMode(false)
        let before = app.mapStatus

        let point = app.place(0.4, 0.4)
        point.press(forDuration: 0.1, thenDragTo: point.withOffset(CGVector(dx: 60, dy: 90)))

        let moved = app.waitForStatus("the map moved") { $0.values["waypoint_xy"] != before.values["waypoint_xy"] }
        XCTAssertEqual(moved.values["start"], before.values["start"])
        XCTAssertEqual(moved.int("waypoints"), 1)

        // The map may still glide a little after the finger.
        Thread.sleep(forTimeInterval: 1)
        app.tapStatusPoint("waypoint_xy", 0)
        XCTAssertTrue(app.buttons["Entfernen"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.mapStatus.values["start"], before.values["start"])
    }

    /// "Rückgängig" and "Leeren" change waypoints: off without any, whether the switch is on or
    /// off; with a route they stay on with the switch off, for its legs.
    func testUndoAndClearOnlyForWaypoints() {
        let app = XCUIApplication.planning()
        let undo = app.buttons["plan-undo"]
        let clear = app.buttons["plan-clear"]
        // Without waypoints "● Aufzeichnen" stands in their place.
        XCTAssertFalse(undo.exists)
        XCTAssertFalse(clear.exists)

        app.setWaypoints([(0.4, 0.4)])
        app.waitForStatus("one waypoint") { $0.int("waypoints") == 1 }
        XCTAssertTrue(undo.isEnabled)
        XCTAssertTrue(clear.isEnabled)

        app.setWaypointMode(false)
        XCTAssertTrue(undo.isEnabled)
        undo.tap()
        app.waitForStatus("waypoint undone") { $0.int("waypoints") == 0 }
        XCTAssertFalse(undo.exists)
        XCTAssertFalse(clear.exists)
    }

    /// With "Wegpunkte setzen" on a tap on a track sets a waypoint (a way back on the same path).
    func testTapOnTrackSetsWaypoint() {
        let app = XCUIApplication.replaying()
        app.waitForStatus("map rendered") { $0.rendered }
        app.recordWalk()
        app.openTour(1)
        app.waitForStatus("track on the map") { $0.values["track_section_xy"] != nil }
        app.setWaypointMode(true)
        // The map glides to the track first.
        Thread.sleep(forTimeInterval: 2)

        app.tapStatusPoint("track_section_xy", 0)
        let status = app.waitForStatus("waypoint on the track") { $0.int("waypoints") == 1 }
        XCTAssertEqual(status.values["section"], "-")
    }

    /// A tap on the line after the rest chooses that section; its row is marked, and a row chooses on the map.
    func testChooseSectionOnMap() {
        let app = XCUIApplication.recordingSections()
        app.waitForStatus("track on the map") { ($0.values["track_section_xy"] ?? "").split(separator: ";").count == 3 }
        Thread.sleep(forTimeInterval: 2)
        XCTAssertEqual(app.mapStatus.values["mode"], "sections")

        app.tapStatusPoint("track_section_xy", 2)
        app.waitForStatus("last section chosen") { $0.values["section"] == "track:2" }
        XCTAssertEqual(app.mapStatus.int("waypoints"), 0)
        XCTAssertEqual(app.descendants(matching: .any)["section-2"].value as? String, "gewählt")

        app.descendants(matching: .any)["section-0"].tap()
        app.waitForStatus("first section chosen") { $0.values["section"] == "track:0" }
        XCTAssertEqual(app.descendants(matching: .any)["section-0"].value as? String, "gewählt")

        // "Wegpunkte setzen" on: the choice goes.
        app.setWaypointMode(true)
        app.waitForStatus("nothing chosen") { $0.values["section"] == "-" }
    }

    /// A section of the recording that runs shows on a card over the map.
    func testRecordingSectionCard() {
        let app = XCUIApplication.replaying(arguments: ["-replaySpeed", "4"])
        app.waitForStatus("map rendered") { $0.rendered }
        app.startRecording("hike")
        app.waitForStatus("recorded line") { $0.values["recording_xy"] != nil }

        app.tapStatusPoint("recording_xy", 0)
        app.waitForStatus("section of the recording chosen") { $0.values["section"] == "recording:0" }
        let text = app.staticTexts["recording-section-text"]
        XCTAssertTrue(text.waitForExistence(timeout: 5))
        XCTAssertTrue(text.label.hasPrefix("Abschnitt 1 · Wandern"), text.label)
        app.buttons["recording-section-close"].tap()
        app.waitForStatus("nothing chosen") { $0.values["section"] == "-" }
        XCTAssertFalse(text.exists)
    }
}
