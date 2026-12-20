import XCTest
@testable import ZeroGridTrail

/// The cases of `apps/base/ui/tests/body-logic.test.mjs` for the typed numbers.
final class BodyInputTests: XCTestCase {
    func testKgReadsACommaOrAPointAndNothingElse() {
        XCTAssertEqual(BodyInput.kg("64,5"), .value(64.5))
        XCTAssertEqual(BodyInput.kg("64.5"), .value(64.5))
        XCTAssertEqual(BodyInput.kg(" 70 "), .value(70))
        XCTAssertEqual(BodyInput.kg("0"), .value(0))
        XCTAssertEqual(BodyInput.kg(""), .value(nil))
        XCTAssertEqual(BodyInput.kg("  "), .value(nil))
        for bad in ["abc", "-1", "1,2,3", "1e3", "64,", ",5", "6 4", "12kg", "3,55", "1.2.3", "+3", "٣"] {
            XCTAssertEqual(BodyInput.kg(bad), .invalid, bad)
        }
    }

    func testLoadGramsEmptyIsNoneAndKilogramsBecomeGrams() {
        XCTAssertEqual(BodyInput.loadGrams(""), .value(nil))
        XCTAssertEqual(BodyInput.loadGrams("  "), .value(nil))
        XCTAssertEqual(BodyInput.loadGrams("3"), .value(3_000))
        XCTAssertEqual(BodyInput.loadGrams("3,5"), .value(3_500))
        XCTAssertEqual(BodyInput.loadGrams("3.5"), .value(3_500))
        XCTAssertEqual(BodyInput.loadGrams(" 3 "), .value(3_000))
        XCTAssertEqual(BodyInput.loadGrams("2,5"), .value(2_500))
        XCTAssertEqual(BodyInput.loadGrams("0"), .value(0))
        XCTAssertEqual(BodyInput.loadGrams("100"), .value(100_000))
        // The range is the core's to say: a number above 100 kg passes, so the page can show the core's text.
        XCTAssertEqual(BodyInput.loadGrams("101"), .value(101_000))
        XCTAssertEqual(BodyInput.loadGrams("100,1"), .value(100_100))
        // Only what does not fit grams is invalid here.
        XCTAssertEqual(BodyInput.loadGrams("4294967"), .value(4_294_967_000))
        XCTAssertEqual(BodyInput.loadGrams("4294968"), .invalid)
        for bad in ["-1", "abc", "1e2", "3,55"] {
            XCTAssertEqual(BodyInput.loadGrams(bad), .invalid, bad)
        }
    }

    func testWholeAndCm() {
        XCTAssertEqual(BodyInput.whole("1985"), .value(1_985))
        XCTAssertEqual(BodyInput.whole(" 1985 "), .value(1_985))
        XCTAssertEqual(BodyInput.whole(""), .value(nil))
        for bad in ["19,85", "-1985", "abc", "1234567890", "19 85"] {
            XCTAssertEqual(BodyInput.whole(bad), .invalid, bad)
        }
        XCTAssertEqual(BodyInput.cm("178"), .value(178))
        XCTAssertEqual(BodyInput.cm(" 178 "), .value(178))
        XCTAssertEqual(BodyInput.cm(""), .value(nil))
        for bad in ["178,5", "1.78", "-5", "cm"] {
            XCTAssertEqual(BodyInput.cm(bad), .invalid, bad)
        }
    }

    func testKgTextWritesOneDecimalWithACommaWithoutAZeroOne() {
        XCTAssertEqual(BodyInput.kgText(3), "3")
        XCTAssertEqual(BodyInput.kgText(64), "64")
        XCTAssertEqual(BodyInput.kgText(64.5), "64,5")
        XCTAssertEqual(BodyInput.kgText(2.25), "2,3")
        XCTAssertEqual(BodyInput.kgText(70.04), "70")
        // Nothing can crash: a negative weight writes as 0, a huge one is held, not a number is empty.
        XCTAssertEqual(BodyInput.kgText(-5), "0")
        XCTAssertEqual(BodyInput.kgText(1e300), "1000000000000")
        XCTAssertEqual(BodyInput.kgText(.nan), "")
    }

    func testLoadTextIsEmptyForNoneAndZero() {
        XCTAssertEqual(BodyInput.loadText(nil), "")
        XCTAssertEqual(BodyInput.loadText(0), "")
        XCTAssertEqual(BodyInput.loadText(3_000), "3")
        XCTAssertEqual(BodyInput.loadText(3_500), "3,5")
        XCTAssertEqual(BodyInput.loadText(100_000), "100")
    }

    func testTodayStartIsTheLocalMidnightInAnyTimeZone() throws {
        for zone in ["Europe/Berlin", "America/Los_Angeles", "Pacific/Auckland"] {
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = try XCTUnwrap(TimeZone(identifier: zone), zone)
            func at(_ day: Int, _ hour: Int, _ minute: Int) throws -> Date {
                try XCTUnwrap(calendar.date(from: DateComponents(year: 2_026, month: 12, day: day, hour: hour, minute: minute)))
            }
            let midnight = Int64(try at(20, 0, 0).timeIntervalSince1970 * 1000)
            XCTAssertEqual(BodyInput.todayStartMs(try at(20, 23, 59), calendar: calendar), midnight, zone)
            XCTAssertEqual(BodyInput.todayStartMs(try at(20, 0, 1), calendar: calendar), midnight, zone)
            XCTAssertEqual(
                BodyInput.todayStartMs(try at(21, 0, 1), calendar: calendar),
                Int64(try at(21, 0, 0).timeIntervalSince1970 * 1000), zone)
        }
    }
}
