import XCTest

final class GuideUITests: XCTestCase {
    /// The first two points of the reference hike in isarwinkel-achensee.
    private let route = "47.6803,11.5741;47.6625,11.5233"

    override func setUp() {
        continueAfterFailure = false
    }

    /// Needs routing data: the package of `isarwinkel-achensee` (`scripts/test.sh` names it).
    private func launch(
        replay: String = "isarwinkel-deviation", route: String? = nil, arguments: [String] = []
    ) throws -> XCUIApplication {
        guard let package = ProcessInfo.processInfo.environment["ISARWINKEL_PACKAGE"], !package.isEmpty else {
            throw XCTSkip("ISARWINKEL_PACKAGE is not set")
        }
        let app = XCUIApplication()
        app.launchArguments = [
            "-selftest", "-resetData", "-importFixture", package, "-route", route ?? self.route,
            "-startCenter", "47.6803,11.5741", "-startZoom", "14",
        ]
        let bundle = Bundle(for: GuideUITests.self)
        if let track = bundle.url(forResource: replay, withExtension: "gpx", subdirectory: "replay") {
            app.launchArguments += ["-replayGPX", track.path]
        }
        app.launchArguments += arguments
        app.launch()
        app.waitForStatus("route planned", timeout: 90) {
            $0.rendered && $0.int("waypoints") == 2 && $0.int("planning") == 0 && $0.int("distance_m") > 0
        }
        return app
    }

    func testLeavingTheRouteReroutesFromThere() throws {
        let app = try launch()
        let toggle = app.buttons["guide-toggle"]
        XCTAssertEqual(toggle.value as? String, "aus")
        toggle.tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        XCTAssertEqual(toggle.value as? String, "an")

        let before = app.mapStatus
        // Off the route the route is planned anew from there, without asking; the guidance goes on.
        let rerouted = app.waitForStatus("rerouted", timeout: 90) {
            $0.int("plans") > before.int("plans") && $0.int("planning") == 0
                && $0.values["start"] != before.values["start"]
        }
        XCTAssertEqual(rerouted.int("waypoints"), 2)
        XCTAssertNotEqual(rerouted.values["guide"], "off")
        XCTAssertEqual(toggle.value as? String, "an")
        XCTAssertFalse(app.alerts.firstMatch.exists)

        // Moving the map ends following; the bar brings it back.
        XCTAssertEqual(app.mapStatus.int("following"), 1)
        app.swipeLeft()
        app.waitForStatus("not following") { $0.int("following") == 0 }
        app.buttons["guide-follow"].tap()
        app.waitForStatus("following again") { $0.int("following") == 1 }

        app.buttons["guide-stop"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForNonExistence(timeout: 5))
        app.waitForStatus("guidance off") { $0.values["guide"] == "off" }
    }

    /// Drawn all the way up, the sheet shows the guidance in place of the summary and the
    /// controls, without "Position folgen": the map is covered. Ended there, the bar goes.
    func testGuideBarInTheRaisedSheet() throws {
        let app = try launch()
        app.buttons["guide-toggle"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        app.swipeLeft()
        app.waitForStatus("not following") { $0.int("following") == 0 }
        XCTAssertTrue(app.buttons["guide-follow"].exists)

        app.raiseSheet(to: .full)
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.otherElements.matching(identifier: "guide-bar").count, 1, "only the one in the sheet")
        XCTAssertFalse(app.buttons["guide-follow"].exists)
        XCTAssertFalse(app.buttons["plan-profile"].exists)
        XCTAssertFalse(app.buttons["guide-toggle"].exists)
        XCTAssertTrue(app.buttons["tab-routes"].exists)

        app.buttons["guide-stop"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForNonExistence(timeout: 5))
        app.waitForStatus("guidance off") { $0.values["guide"] == "off" }
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
        XCTAssertFalse(app.staticTexts["guide-arrived"].exists, "ended by hand, nothing arrived")
    }

    /// Arriving while the sheet stands at the top: "Ziel erreicht" shows there, once, and goes
    /// again without leaving an empty bar. The route ends where the walk of `isarwinkel-turn` ends.
    func testArrivalInTheRaisedSheet() throws {
        let app = try launch(
            replay: "isarwinkel-turn", route: "47.6803,11.5741;47.682455,11.572833",
            arguments: ["-replaySpeed", "4"])
        app.buttons["guide-toggle"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        app.raiseSheet(to: .full)

        let arrived = app.staticTexts["guide-arrived"]
        XCTAssertTrue(arrived.waitForExistence(timeout: 90))
        XCTAssertEqual(app.staticTexts.matching(identifier: "guide-arrived").count, 1)
        XCTAssertFalse(app.otherElements["guide-bar"].exists)
        app.waitForStatus("guidance ended on arrival") { $0.values["guide"] == "off" }
        XCTAssertTrue(arrived.waitForNonExistence(timeout: 15))
        XCTAssertFalse(app.otherElements["guide-bar"].exists)
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
    }

    /// A walk along the route through its first turn, a left one: the field
    /// above the bar comes before the turn and goes after it.
    func testTurnBannerAppearsAndGoes() throws {
        let app = try launch(replay: "isarwinkel-turn")
        app.buttons["guide-toggle"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        let banner = app.descendants(matching: .any)["turn-banner"]
        XCTAssertTrue(banner.waitForExistence(timeout: 60))
        XCTAssertTrue(banner.label.contains("links"), banner.label)
        XCTAssertTrue(banner.waitForNonExistence(timeout: 30))
        XCTAssertNotEqual(app.mapStatus.values["guide"], "off")
        XCTAssertEqual(app.mapStatus.values["guide"], "on_route")
    }

    /// The Isarwinkel package with the GPS replaced by a walk, without a route.
    private func launchWithoutRoute() throws -> XCUIApplication {
        guard let package = ProcessInfo.processInfo.environment["ISARWINKEL_PACKAGE"], !package.isEmpty else {
            throw XCTSkip("ISARWINKEL_PACKAGE is not set")
        }
        let app = XCUIApplication()
        app.launchArguments = [
            "-selftest", "-resetData", "-importFixture", package,
            "-startCenter", "47.6803,11.5741", "-startZoom", "15",
        ]
        let bundle = Bundle(for: GuideUITests.self)
        if let track = bundle.url(forResource: "isarwinkel-deviation", withExtension: "gpx", subdirectory: "replay") {
            app.launchArguments += ["-replayGPX", track.path]
        }
        app.launch()
        app.waitForStatus("map rendered", timeout: 90) { $0.rendered }
        return app
    }

    private func locate(_ app: XCUIApplication) {
        app.buttons["center-location"].tap()
        XCTAssertTrue(app.staticTexts["location-accuracy"].waitForExistence(timeout: 20))
    }

    /// The first waypoint offers the way there from the own position; "Hierher führen" also guides.
    /// Without a position there is no card: the tap is a waypoint.
    func testFirstWaypointGuidesThere() throws {
        let app = try launchWithoutRoute()
        let card = app.otherElements["map-point"]
        app.setWaypointMode(true)

        app.place(0.3, 0.45).tap()
        app.waitForStatus("first point") { $0.int("waypoints") == 1 }
        XCTAssertFalse(card.exists)
        app.buttons["plan-clear"].tap()
        app.waitForStatus("cleared") { $0.int("waypoints") == 0 }

        locate(app)
        app.place(0.3, 0.45).tap()
        XCTAssertTrue(app.buttons["guide-here"].waitForExistence(timeout: 5))
        app.buttons["guide-here"].tap()
        XCTAssertTrue(card.waitForNonExistence(timeout: 10))
        app.waitForStatus("route planned", timeout: 90) {
            $0.int("waypoints") == 2 && $0.int("planning") == 0 && $0.int("distance_m") > 0
        }
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        XCTAssertEqual(app.buttons["guide-toggle"].value as? String, "an")
        XCTAssertEqual(app.mapStatus.values["mode"], "waypoints")
    }

    /// The first point offers the way from the own position; afterwards taps add points.
    func testFirstPointOffersTheWayFromThePosition() throws {
        let app = try launchWithoutRoute()
        app.setWaypointMode(true)
        locate(app)
        app.place(0.3, 0.45).tap()
        XCTAssertTrue(app.staticTexts["Von meinem Standort hierher?"].waitForExistence(timeout: 5))
        app.buttons["route-here"].tap()
        app.waitForStatus("route from the position", timeout: 90) {
            $0.int("waypoints") == 2 && $0.int("planning") == 0 && $0.int("distance_m") > 0
        }
        XCTAssertEqual(app.mapStatus.int("picking"), 1)
        XCTAssertEqual(app.mapStatus.values["guide"], "off")

        app.place(0.7, 0.4).tap()
        app.waitForStatus("third point", timeout: 90) { $0.int("waypoints") == 3 && $0.int("planning") == 0 }
        XCTAssertFalse(app.otherElements["map-point"].exists)
    }

    /// Guiding without a recording: the tiles count since the guidance began, "Noch bis Ziel"
    /// has a value; instead of pause and end, "Führen beenden"; "Route" is one tap away.
    func testTripTilesWhileGuidingWithoutRecording() throws {
        let app = try launch()
        app.buttons["guide-toggle"].tap()
        XCTAssertTrue(app.otherElements["guide-bar"].waitForExistence(timeout: 10))
        app.raiseSheet(to: .half)

        let tripPage = app.buttons["half-trip"]
        XCTAssertTrue(tripPage.waitForExistence(timeout: 5))
        XCTAssertTrue(tripPage.isSelected)
        let toDestination = app.descendants(matching: .any)["trip-tile-toDestination"]
        XCTAssertTrue(toDestination.waitForExistence(timeout: 5))
        expectation(for: NSPredicate(format: "value != %@", "–"), evaluatedWith: toDestination)
        waitForExpectations(timeout: 30)
        XCTAssertFalse(app.buttons["recording-pause"].exists)
        XCTAssertTrue(app.buttons["trip-guide-stop"].exists)

        app.buttons["half-route"].tap()
        XCTAssertTrue(app.buttons["route-save"].waitForExistence(timeout: 5))
    }
}
