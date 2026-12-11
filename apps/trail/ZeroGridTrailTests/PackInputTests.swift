import XCTest
@testable import ZeroGridTrail

/// The typed numbers of the packing pages, read as Base reads them
/// (`parseGrams`, `parseWhole` in `apps/base/ui/src/gear-logic.ts`, cases of
/// `apps/base/ui/tests/gear-logic.test.mjs`).
final class PackInputTests: XCTestCase {
    func testGramsReadsDigitsWithBlanksAtTheEdgeOnly() {
        XCTAssertEqual(PackInput.grams(""), .value(nil))
        XCTAssertEqual(PackInput.grams("  "), .value(nil))
        XCTAssertEqual(PackInput.grams(" 310 "), .value(310))
        XCTAssertEqual(PackInput.grams("0"), .value(0))
        for bad in ["1,2", "1.2", "1,2 kg", "1 kg", "-5", "12g", "1e3", "1 2", "+5"] {
            XCTAssertEqual(PackInput.grams(bad), .invalid, bad)
        }
    }

    func testWholeFollowsTheSameRule() {
        XCTAssertEqual(PackInput.whole(""), .value(nil))
        XCTAssertEqual(PackInput.whole("  "), .value(nil))
        XCTAssertEqual(PackInput.whole(" 2000 "), .value(2000))
        XCTAssertEqual(PackInput.whole("0"), .value(0))
        XCTAssertEqual(PackInput.whole("100"), .value(100))
        for bad in ["1,2", "1.2", "-5", "12m", "1e3"] {
            XCTAssertEqual(PackInput.whole(bad), .invalid, bad)
        }
    }

    /// A line break at the edge counts as a blank, as JavaScript's `trim` has it.
    func testLineBreakAtTheEdgeIsABlank() {
        XCTAssertEqual(PackInput.grams("\n310\t"), .value(310))
    }

    /// Only the digits 0 to 9, as `\d` in Base: no other script's digits.
    func testOnlyAsciiDigits() {
        XCTAssertEqual(PackInput.grams("٣١٠"), .invalid)
        XCTAssertEqual(PackInput.whole("３"), .invalid)
    }

    /// The range is the core's to check; more than nine digits never become a number.
    func testMoreThanNineDigitsAreInvalid() {
        XCTAssertEqual(PackInput.grams("123456789"), .value(123_456_789))
        XCTAssertEqual(PackInput.whole("123456789"), .value(123_456_789))
        for long in ["1234567890", String(repeating: "9", count: 400)] {
            XCTAssertEqual(PackInput.grams(long), .invalid)
            XCTAssertEqual(PackInput.whole(long), .invalid)
        }
    }
}
