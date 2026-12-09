import XCTest
@testable import ZeroGridTrail

final class TripTilesTests: XCTestCase {
    private let suite = "TripTilesTests"
    private let zone = TimeZone(identifier: "Europe/Berlin")!

    override func setUp() {
        UserDefaults().removePersistentDomain(forName: suite)
    }

    override func tearDown() {
        UserDefaults().removePersistentDomain(forName: suite)
    }

    private func info(source: String = "recording") -> TripInfo {
        TripInfo(
            source: source, speedMps: 1.28, eleM: 1284.4, distanceM: 7300, elapsedS: 6120, movingS: 5400,
            ascentM: 412, descentM: nil, avgMovingSpeedMps: 1.2, toDestinationM: nil, arrivalMs: nil)
    }

    private func date(hour: Int, minute: Int) -> Date {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        let parts = DateComponents(year: 2026, month: 12, day: 8, hour: hour, minute: minute)
        return calendar.date(from: parts)!
    }

    func testParseFallsBackToTheDefaults() {
        XCTAssertEqual(TripTile.parse(nil), TripTile.defaults)
        XCTAssertEqual(TripTile.parse("abc"), TripTile.defaults)
        XCTAssertEqual(TripTile.parse([String]()), TripTile.defaults)
        XCTAssertEqual(TripTile.parse(["wind"]), TripTile.defaults)
    }

    func testParseDropsUnknownAndRepeated() {
        XCTAssertEqual(TripTile.parse(["speed", "speed", "wind", "clock"]), [.speed, .clock])
    }

    func testParseCutsAfterSix() {
        let seven = ["speed", "avgSpeed", "elevation", "ascent", "descent", "distance", "time"]
        XCTAssertEqual(
            TripTile.parse(seven), [.speed, .avgSpeed, .elevation, .ascent, .descent, .distance])
    }

    func testSaveThenLoadKeepsTheOrder() {
        let defaults = UserDefaults(suiteName: suite)!
        let tiles: [TripTile] = [.clock, .distance, .speed]
        TripTile.save(tiles, defaults)
        XCTAssertEqual(TripTile.load(defaults), tiles)
    }

    func testLoadWithoutAStoredValueGivesTheDefaults() {
        XCTAssertEqual(TripTile.load(UserDefaults(suiteName: suite)!), TripTile.defaults)
    }

    func testTexts() {
        let now = date(hour: 13, minute: 5)
        let trip = info()
        // Numbers as `Format` writes them: a point between thousands, two decimals for kilometres.
        XCTAssertEqual(TripTile.speed.text(trip, now: now, zone: zone).value, "4,6")
        XCTAssertEqual(TripTile.speed.text(trip, now: now, zone: zone).unit, "km/h")
        XCTAssertEqual(TripTile.avgSpeed.text(trip, now: now, zone: zone).value, "4,3")
        XCTAssertEqual(TripTile.elevation.text(trip, now: now, zone: zone).value, "1.284")
        XCTAssertEqual(TripTile.elevation.text(trip, now: now, zone: zone).unit, "m")
        XCTAssertEqual(TripTile.ascent.text(trip, now: now, zone: zone).value, "412")
        XCTAssertEqual(TripTile.distance.text(trip, now: now, zone: zone).value, "7,30")
        XCTAssertEqual(TripTile.distance.text(trip, now: now, zone: zone).unit, "km")
        XCTAssertEqual(TripTile.time.text(trip, now: now, zone: zone).value, "1:42")
        XCTAssertEqual(TripTile.time.text(trip, now: now, zone: zone).unit, "h")
        XCTAssertEqual(TripTile.movingTime.text(trip, now: now, zone: zone).value, "1:30")
        XCTAssertEqual(TripTile.clock.text(trip, now: now, zone: zone).value, "13:05")
        XCTAssertEqual(TripTile.clock.text(trip, now: now, zone: zone).unit, "")
    }

    func testMissingValues() {
        let now = date(hour: 13, minute: 5)
        let trip = info()
        for tile in [TripTile.descent, .toDestination, .arrival] {
            let text = tile.text(trip, now: now, zone: zone)
            XCTAssertEqual(text.value, "–")
            XCTAssertEqual(text.unit, "")
        }
    }

    func testArrivalIsShownInTheZone() {
        let arrival = date(hour: 15, minute: 40)
        let trip = TripInfo(
            source: "guidance", speedMps: nil, eleM: nil, distanceM: 0, elapsedS: 0, movingS: 0,
            ascentM: nil, descentM: nil, avgMovingSpeedMps: nil, toDestinationM: 2500,
            arrivalMs: Int64(arrival.timeIntervalSince1970 * 1000))
        XCTAssertEqual(TripTile.arrival.text(trip, now: Date(), zone: zone).value, "15:40")
        XCTAssertEqual(TripTile.toDestination.text(trip, now: Date(), zone: zone).value, "2,50")
    }

    func testWithoutATripTheSumsAreMissing() {
        let now = date(hour: 13, minute: 5)
        let trip = info(source: "none")
        for tile in [TripTile.distance, .time, .movingTime, .ascent, .descent, .avgSpeed] {
            XCTAssertEqual(tile.text(trip, now: now, zone: zone).value, "–", "\(tile)")
        }
        XCTAssertEqual(TripTile.speed.text(trip, now: now, zone: zone).value, "4,6")
    }
}
