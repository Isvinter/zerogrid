import CoreLocation
import XCTest
@testable import ZeroGridTrail

@MainActor
private final class FakeHost: RouteHereHost {
    var hasRoute = false
    var isReplacingRoute = false
    var position: CLLocation?
    var start = RouteStart.ready
    var started: [(CLLocationCoordinate2D, CLLocationCoordinate2D)] = []
    var appended: [CLLocationCoordinate2D] = []
    var begun: [CLLocationCoordinate2D] = []
    var acceptsRoute = true

    func routeStart(position: KnownPosition, target: CLLocationCoordinate2D) async -> RouteStart { start }

    func startRoute(from: CLLocationCoordinate2D, to: CLLocationCoordinate2D) -> Bool {
        guard acceptsRoute else { return false }
        started.append((from, to))
        return true
    }

    func appendTarget(_ to: CLLocationCoordinate2D) -> Bool {
        guard acceptsRoute else { return false }
        appended.append(to)
        return true
    }

    func beginRoute(at: CLLocationCoordinate2D) -> Bool {
        guard acceptsRoute else { return false }
        begun.append(at)
        return true
    }
}

@MainActor
final class RouteHereFlowTests: XCTestCase {
    private let target = CLLocationCoordinate2D(latitude: 47.52, longitude: 11.58)
    private let fix = CLLocation(latitude: 47.5, longitude: 11.56)

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<300 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    private func flow(_ host: FakeHost) -> (RouteHereFlow, Counts) {
        let flow = RouteHereFlow(host: host)
        let counts = Counts()
        flow.onDone = { counts.done += 1 }
        flow.onGuide = { counts.guided += 1 }
        flow.onPoint = { counts.marks.append($0) }
        return (flow, counts)
    }

    private final class Counts {
        var done = 0
        var guided = 0
        var marks: [CLLocationCoordinate2D?] = []
    }

    func testTappedPointIsOfferedMarkedAndDismissed() {
        let (flow, counts) = flow(FakeHost())
        flow.offer(target)
        XCTAssertEqual(flow.point, MapPoint(lat: target.latitude, lon: target.longitude, placed: false))
        XCTAssertEqual(counts.marks.last??.latitude, target.latitude)
        flow.dismiss()
        XCTAssertNil(flow.point)
        XCTAssertNil(counts.marks.last ?? nil)
    }

    /// The place under a long press gets its card; it is no waypoint, and nothing is planned.
    func testALongPressOffersThePlace() {
        let host = FakeHost()
        host.hasRoute = true
        let (flow, counts) = flow(host)
        XCTAssertTrue(flow.offer(target), "the card shows")
        XCTAssertEqual(flow.point?.placed, false)
        XCTAssertEqual(counts.marks.last??.latitude, target.latitude)
        XCTAssertTrue(host.begun.isEmpty && host.appended.isEmpty && host.started.isEmpty)
        XCTAssertEqual(counts.done, 0)

        flow.dismiss()
        host.isReplacingRoute = true
        XCTAssertFalse(flow.offer(target), "no card while another route is being loaded")
        XCTAssertNil(flow.point)
    }

    /// A placed point is a waypoint already: no mark of its own.
    func testPlacedPointIsNotMarked() {
        let (flow, counts) = flow(FakeHost())
        flow.offer(target, placed: true)
        XCTAssertEqual(flow.point?.placed, true)
        XCTAssertEqual(counts.marks.count, 1)
        XCTAssertNil(counts.marks[0])
    }

    private func kim(_ lat: Double, minutes: Double, user: String = "kim") -> MapPoint {
        let now = Date()
        let at = Int64((now.timeIntervalSince1970 - minutes * 60) * 1000)
        return MapPoint(
            LivePositionInfo(
                user: user, name: "Kim", lat: lat, lon: 11.58, accuracyM: 12, courseDeg: nil, atMs: at - 1,
                untilMs: nil),
            now: now, calendar: .current)
    }

    /// Somebody who sends the live position: the card names them and how old it is.
    func testAPersonHasATitle() {
        let (flow, counts) = flow(FakeHost())
        var chosen: [String?] = []
        flow.onPerson = { chosen.append($0) }
        XCTAssertTrue(flow.offer(kim(47.52, minutes: 4)))
        XCTAssertEqual(flow.point?.title, "Kim · vor 4 min")
        XCTAssertEqual(flow.point?.facts, "± 12 m · bis zum Ausschalten")
        XCTAssertEqual(flow.point?.placed, false)
        XCTAssertNil(counts.marks.last ?? nil, "their dot is the mark")
        XCTAssertEqual(chosen.last, "kim")

        flow.offer(target)
        XCTAssertNil(flow.point?.title, "any other place has none")
        XCTAssertEqual(chosen.last, .some(nil))
        XCTAssertEqual(counts.marks.last??.latitude, target.latitude)
    }

    /// The card goes along with the person, and the route goes to where they are at the tap.
    func testTheCardFollowsThePerson() async {
        let host = FakeHost()
        host.position = fix
        let (flow, _) = flow(host)
        flow.offer(kim(47.52, minutes: 4))
        flow.follow([kim(47.6, minutes: 8, user: "sam"), kim(47.53, minutes: 0)])
        XCTAssertEqual(flow.point?.title, "Kim · gerade eben")
        XCTAssertEqual(flow.point?.lat, 47.53)
        guard let at = flow.point?.coordinate else { return XCTFail("the card stays") }
        flow.routeHere(to: at)
        // It moves on while the route is being prepared.
        flow.follow([kim(47.54, minutes: 0)])
        XCTAssertTrue(flow.busy)
        await wait("route started") { host.started.count == 1 }
        XCTAssertEqual(host.started[0].1.latitude, 47.53)
    }

    /// Ended, or another account: the card goes. One of any other place stays.
    func testTheCardGoesWithThePerson() {
        let (flow, _) = flow(FakeHost())
        var chosen: [String?] = []
        flow.onPerson = { chosen.append($0) }
        flow.offer(kim(47.52, minutes: 4))
        flow.follow([])
        XCTAssertNil(flow.point)
        XCTAssertEqual(chosen.last, .some(nil))

        flow.offer(target)
        flow.follow([])
        XCTAssertNotNil(flow.point)
    }

    /// "Route hierher" plans from the position at once; then taps add points.
    func testRouteHereStartsFromThePosition() async {
        let host = FakeHost()
        host.position = fix
        let (flow, counts) = flow(host)
        flow.offer(target)
        flow.routeHere(to: target)
        await wait("route started") { host.started.count == 1 }
        XCTAssertEqual(host.started[0].0.latitude, fix.coordinate.latitude)
        XCTAssertEqual(host.started[0].1.latitude, target.latitude)
        XCTAssertNil(flow.point)
        XCTAssertFalse(flow.busy)
        XCTAssertEqual(counts.done, 1)
        XCTAssertEqual(counts.guided, 0)
    }

    /// "Hierher führen" plans from the position and asks for the guidance.
    func testGuideHereAsksForTheGuidance() async {
        let host = FakeHost()
        host.position = fix
        host.hasRoute = true
        let (flow, counts) = flow(host)
        flow.guideHere(to: target)
        await wait("route started") { host.started.count == 1 }
        XCTAssertEqual(counts.guided, 1)
    }

    func testWithoutPositionNothingIsPlannedFromIt() {
        let host = FakeHost()
        let (flow, counts) = flow(host)
        flow.routeHere(to: target)
        XCTAssertEqual(flow.message, RouteHereFlow.noPosition)
        XCTAssertTrue(host.started.isEmpty)
        XCTAssertEqual(counts.done, 0)
    }

    func testPositionOnAnotherMapIsTold() async {
        let host = FakeHost()
        host.position = fix
        host.start = .otherMap
        let (flow, _) = flow(host)
        flow.offer(target)
        flow.routeHere(to: target)
        await wait("told") { flow.message == RouteHereFlow.otherMap }
        XCTAssertTrue(host.started.isEmpty)
        XCTAssertNotNil(flow.point)
    }

    /// Without a position the route begins at the place.
    func testPlanFromBeginsTheRouteThere() {
        let host = FakeHost()
        let (flow, counts) = flow(host)
        flow.offer(target)
        flow.startHere(target, placed: false)
        XCTAssertEqual(host.begun.first?.latitude, target.latitude)
        XCTAssertNil(flow.point)
        XCTAssertEqual(counts.done, 1)
    }

    func testStartTitle() {
        let title = RouteHereFlow.startTitle
        XCTAssertEqual(title(true, true, true), "Hier starten")
        XCTAssertNil(title(false, true, true))
        XCTAssertNil(title(false, false, true))
        XCTAssertEqual(title(false, true, false), "Neue Route ab hier")
        XCTAssertEqual(title(false, false, false), "Hier starten")
    }

    func testStartHereBeginsTheRouteAndTurnsWaypointsOn() {
        let host = FakeHost()
        host.position = fix
        let (flow, counts) = flow(host)
        var on = 0
        flow.onStartHere = { on += 1 }
        flow.offer(target)
        flow.startHere(target, placed: false)
        XCTAssertEqual(host.begun.count, 1)
        XCTAssertNil(flow.point)
        XCTAssertEqual(counts.done, 1)
        XCTAssertEqual(on, 1)
    }

    func testStartHereAtAPlacedPointOnlyClosesTheCard() {
        let host = FakeHost()
        host.position = fix
        let (flow, counts) = flow(host)
        var on = 0
        flow.onStartHere = { on += 1 }
        flow.offer(target, placed: true)
        XCTAssertNotNil(flow.point)
        flow.startHere(target, placed: true)
        XCTAssertTrue(host.begun.isEmpty)
        XCTAssertNil(flow.point)
        XCTAssertEqual(on, 1)
        XCTAssertEqual(counts.done, 1)
    }

    func testStartHereWhileReplacingDoesNothing() {
        let host = FakeHost()
        host.isReplacingRoute = true
        let (flow, counts) = flow(host)
        var on = 0
        flow.onStartHere = { on += 1 }
        flow.startHere(target, placed: false)
        XCTAssertTrue(host.begun.isEmpty)
        XCTAssertEqual(on, 0)
        XCTAssertEqual(counts.done, 0)
    }

    func testStartHereRefusedByThePlanningDoesNotTurnWaypointsOn() {
        let host = FakeHost()
        host.acceptsRoute = false
        let (flow, counts) = flow(host)
        var on = 0
        flow.onStartHere = { on += 1 }
        flow.startHere(target, placed: false)
        XCTAssertEqual(on, 0)
        XCTAssertEqual(counts.done, 0)
    }

    func testGuidingDefaultsToFalse() {
        XCTAssertFalse(RouteHereFlow(host: FakeHost()).guiding())
    }

    func testAppendAddsTheTarget() {
        let host = FakeHost()
        host.hasRoute = true
        let (flow, counts) = flow(host)
        flow.append(target)
        XCTAssertEqual(host.appended.count, 1)
        XCTAssertEqual(counts.done, 1)
    }

    /// An answer about an earlier place does nothing once another is chosen.
    func testLateAnswerIsDropped() async {
        let host = FakeHost()
        host.position = fix
        let (flow, _) = flow(host)
        flow.offer(target)
        flow.routeHere(to: target)
        flow.dismiss()
        try? await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertTrue(host.started.isEmpty)
        XCTAssertFalse(flow.busy)
    }

    func testRouteBeingReplacedTakesNothing() {
        let host = FakeHost()
        host.isReplacingRoute = true
        let (flow, counts) = flow(host)
        flow.offer(target)
        XCTAssertNil(flow.point)
        flow.startHere(target, placed: false)
        XCTAssertTrue(host.begun.isEmpty)
        XCTAssertEqual(counts.done, 0)
    }
}
