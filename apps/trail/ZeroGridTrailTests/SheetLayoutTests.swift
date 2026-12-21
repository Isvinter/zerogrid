import SwiftUI
import XCTest
@testable import ZeroGridTrail

@MainActor
final class SheetLayoutTests: XCTestCase {
    /// "Route" is always there, also during a recording without a route: its sliders of the map.
    func testHalfPages() {
        XCTAssertEqual(SheetLayout.halfPages(recording: false, guiding: false), [.route])
        XCTAssertEqual(SheetLayout.halfPages(recording: true, guiding: false), [.trip, .route])
        XCTAssertEqual(SheetLayout.halfPages(recording: false, guiding: true), [.trip, .route])
        XCTAssertEqual(SheetLayout.halfPages(recording: true, guiding: true), [.trip, .route])
    }

    /// Below the top step the summary; at the top the guidance while it runs, else nothing.
    func testTop() {
        XCTAssertEqual(SheetLayout.top(step: .collapsed, guiding: false), .summary)
        XCTAssertEqual(SheetLayout.top(step: .collapsed, guiding: true), .summary)
        XCTAssertEqual(SheetLayout.top(step: .half, guiding: false), .summary)
        XCTAssertEqual(SheetLayout.top(step: .half, guiding: true), .summary)
        XCTAssertEqual(SheetLayout.top(step: .full, guiding: false), SheetTop.none)
        XCTAssertEqual(SheetLayout.top(step: .full, guiding: true), .guide)
    }

    func testHalfPageFallsBackToTheFirst() {
        XCTAssertEqual(SheetLayout.halfPage(wanted: .trip, pages: [.route]), .route)
        XCTAssertEqual(SheetLayout.halfPage(wanted: .route, pages: [.trip, .route]), .route)
    }

    func testChrome() {
        XCTAssertEqual(
            SheetLayout.chrome(step: .collapsed, searchOpen: false, recording: true, voiceRunning: false),
            MapChrome(waypointToggle: true, mediaRow: true, camera: false, locationButton: true, messages: true))
        XCTAssertTrue(
            SheetLayout.chrome(step: .half, searchOpen: false, recording: false, voiceRunning: false).camera)
        XCTAssertTrue(
            SheetLayout.chrome(step: .half, searchOpen: false, recording: false, voiceRunning: false).waypointToggle)
        XCTAssertEqual(
            SheetLayout.chrome(step: .full, searchOpen: false, recording: true, voiceRunning: false),
            MapChrome(waypointToggle: false, mediaRow: false, camera: false, locationButton: false, messages: false))
        XCTAssertTrue(
            SheetLayout.chrome(step: .full, searchOpen: false, recording: true, voiceRunning: true).mediaRow)
        XCTAssertTrue(
            SheetLayout.chrome(step: .collapsed, searchOpen: true, recording: true, voiceRunning: true).mediaRow)
        XCTAssertEqual(
            SheetLayout.chrome(step: .collapsed, searchOpen: true, recording: false, voiceRunning: false),
            MapChrome(waypointToggle: false, mediaRow: false, camera: false, locationButton: true, messages: true))
    }

    /// The way to the messages stands where the button of the own position does: at the lower
    /// and the middle step, also with the search open and during a recording; not at the top.
    func testChromeMessages() {
        for recording in [false, true] {
            XCTAssertTrue(
                SheetLayout.chrome(step: .collapsed, searchOpen: false, recording: recording, voiceRunning: false).messages)
            XCTAssertTrue(
                SheetLayout.chrome(step: .half, searchOpen: false, recording: recording, voiceRunning: false).messages)
            XCTAssertFalse(
                SheetLayout.chrome(step: .full, searchOpen: false, recording: recording, voiceRunning: recording).messages)
            XCTAssertTrue(
                SheetLayout.chrome(step: .collapsed, searchOpen: true, recording: recording, voiceRunning: false).messages)
            XCTAssertTrue(
                SheetLayout.chrome(step: .half, searchOpen: true, recording: recording, voiceRunning: false).messages)
        }
    }

    func testBottomInset() {
        XCTAssertEqual(SheetLayout.bottomInset(step: .collapsed, halfHeight: 380, safeAreaBottom: 0), 142)
        XCTAssertEqual(SheetLayout.bottomInset(step: .collapsed, halfHeight: 380, safeAreaBottom: 34), 176)
        XCTAssertEqual(SheetLayout.bottomInset(step: .half, halfHeight: 380, safeAreaBottom: 0), 390)
        XCTAssertEqual(SheetLayout.bottomInset(step: .half, halfHeight: 380, safeAreaBottom: 34), 424)
        XCTAssertEqual(SheetLayout.bottomInset(step: .full, halfHeight: 380, safeAreaBottom: 34), 424)
    }

    func testHalfHeightFollowsTheScreen() {
        XCTAssertEqual(SheetLayout.halfHeight(screenHeight: 926), 417)
        XCTAssertEqual(SheetLayout.halfHeight(screenHeight: 667), 300)
        let model = SheetModel()
        model.setScreenHeight(926)
        XCTAssertEqual(model.halfHeight, 417)
        model.detent = model.halfDetent
        XCTAssertEqual(model.step, .half)
        // Not while the sheet stands at the half step: it would fall out of its detents.
        model.setScreenHeight(667)
        XCTAssertEqual(model.halfHeight, 417)
    }

    func testStepFollowsTheDetent() {
        let model = SheetModel()
        XCTAssertEqual(model.step, .collapsed)
        model.detent = model.halfDetent
        XCTAssertEqual(model.step, .half)
        model.detent = .large
        XCTAssertEqual(model.step, .full)
    }

    func testOpenSettingsAtAPage() {
        let model = SheetModel()
        model.openSettings(.connections)
        XCTAssertEqual(model.detent, .large)
        XCTAssertEqual(model.tab, .settings)
        XCTAssertEqual(model.settingsPath, [.connections])

        model.open(.maps)
        XCTAssertEqual(model.tab, .maps)

        model.openSettings(nil)
        XCTAssertEqual(model.settingsPath, [])
    }

    /// Only leaving "Körperdaten" on the path tells the hook: going back, or the path replaced by another page.
    /// Another tab, a lowered sheet or a path that keeps the page do not.
    func testLeavingTheBodyPageTellsOnce() {
        let model = SheetModel()
        var left = 0
        model.onBodyPageLeft = { left += 1 }
        model.openSettings(.body)
        XCTAssertEqual(left, 0)
        model.openSettings(.body)
        model.tab = .tours
        model.collapse()
        model.detent = .large
        model.tab = .settings
        XCTAssertEqual(model.settingsPath, [.body])
        XCTAssertEqual(left, 0, "path unchanged")

        // Back (the navigation pops the page).
        model.settingsPath.removeLast()
        XCTAssertEqual(left, 1)
        model.settingsPath = []
        XCTAssertEqual(left, 1, "not on the path before")

        // Replaced by another page.
        model.openSettings(.body)
        model.openSettings(.connections)
        XCTAssertEqual(left, 2)
        model.openSettings(nil)
        XCTAssertEqual(left, 2)
    }

    func testCollapseKeepsTheTab() {
        let model = SheetModel()
        model.open(.tours)
        model.collapse()
        XCTAssertEqual(model.tab, .tours)
        XCTAssertEqual(model.step, .collapsed)
    }

    /// A notice of the tours (e.g. photos that could not be deleted) stands where it can be
    /// seen: in the sheet at its top step, which covers the map; on the map below it. Never both.
    func testTracksMessageInTheSheetOnlyAtTheTop() {
        XCTAssertFalse(SheetLayout.tracksMessageInSheet(step: .collapsed))
        XCTAssertFalse(SheetLayout.tracksMessageInSheet(step: .half))
        XCTAssertTrue(SheetLayout.tracksMessageInSheet(step: .full))
    }

    func testShowsTour() {
        XCTAssertTrue(SheetLayout.showsTour(selected: true, overTour: false))
        XCTAssertFalse(SheetLayout.showsTour(selected: true, overTour: true))
        XCTAssertFalse(SheetLayout.showsTour(selected: false, overTour: true))
    }

    func testLinksDrawTheTabsOverTheTour() {
        let model = SheetModel()
        XCTAssertFalse(model.overTour)
        model.openSettings(.connections)
        XCTAssertTrue(model.overTour)
        model.detent = model.halfDetent
        XCTAssertFalse(model.overTour)

        model.open(.maps)
        XCTAssertTrue(model.overTour)
        model.collapse()
        XCTAssertFalse(model.overTour)

        model.open(.maps)
        model.showTour()
        XCTAssertFalse(model.overTour)
    }

    /// "Öffnen" in a conversation: the tab "Routen" over all else, and the row opens once.
    func testRevealRouteIsUsedOnce() {
        let model = SheetModel()
        model.reveal(route: "r2")
        XCTAssertEqual(model.tab, .routes)
        XCTAssertEqual(model.step, .full)
        XCTAssertTrue(model.overTour)
        XCTAssertNil(model.takeRevealRoute(among: ["r1"]), "just taken over, the list does not have it yet")
        XCTAssertEqual(model.takeRevealRoute(among: ["r1", "r2"]), "r2")
        XCTAssertNil(model.takeRevealRoute(among: ["r1", "r2"]))
    }

    /// A route that never came to the list does not open its row later, out of the blue.
    func testRevealRouteIsForgottenElsewhere() {
        let model = SheetModel()
        let ways: [(SheetModel) -> Void] = [
            { $0.tab = .tours }, { $0.open(.routes) }, { $0.openSettings(nil) }, { $0.collapse() },
            { $0.detent = $0.halfDetent },
        ]
        for (index, way) in ways.enumerated() {
            model.reveal(route: "r1")
            way(model)
            XCTAssertNil(model.takeRevealRoute(among: ["r1"]), "way \(index)")
        }
    }

    func testTripStartedShowsTheTrip() {
        let model = SheetModel()
        model.tripStarted()
        XCTAssertEqual(model.half, .trip)
    }
}
