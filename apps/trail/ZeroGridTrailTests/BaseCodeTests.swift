import XCTest
@testable import ZeroGridTrail

final class BaseCodeTests: XCTestCase {
    private let pair = "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z"

    /// Stands in for the core, which reads the whole code.
    private func isPairCode(_ text: String) -> Bool {
        text.hasPrefix("zerogrid://pair?")
    }

    func testPairCode() {
        XCTAssertEqual(BaseCode.classify(pair, isPairCode: isPairCode), .pair(pair))
        // A line break around the code is none of its content.
        XCTAssertEqual(BaseCode.classify(" \(pair)\n", isPairCode: isPairCode), .pair(pair))
    }

    func testAccountCodes() {
        let login = "zerogrid://login?v=1&server=http%3A%2F%2F192.0.2.1%3A8770%2F&code=ABCDEFGHJKLM"
        let invite = "zerogrid://invite?v=1&code=ABCDEFGHJKLM"
        XCTAssertEqual(BaseCode.classify(login, isPairCode: isPairCode), .account(login))
        XCTAssertEqual(BaseCode.classify(invite, isPairCode: isPairCode), .account(invite))
    }

    func testPlainAddress() {
        XCTAssertEqual(
            BaseCode.classify("http://192.0.2.1:8765/", isPairCode: isPairCode), .address("http://192.0.2.1:8765/"))
    }

    func testForeignCodes() {
        for text in ["WIFI:S:x;;", "", "https://", "192.0.2.1:8765", "zerogrid://pair"] {
            XCTAssertNil(BaseCode.classify(text, isPairCode: isPairCode), text)
        }
    }

    /// A pairing code the core cannot read is no address either.
    func testBrokenPairCodeIsNothing() {
        XCTAssertNil(BaseCode.classify(pair, isPairCode: { _ in false }))
    }
}
