import XCTest
@testable import ZeroGridTrail

final class ConnectionStateTests: XCTestCase {
    private let base = "http://192.0.2.1:8765/"
    private let server = "http://192.0.2.2:8770/"

    func testBaseStates() {
        XCTAssertEqual(ConnectionState.base(source: "", paired: false, catalogError: nil), .none)
        XCTAssertEqual(ConnectionState.base(source: base, paired: false, catalogError: nil), .mapsOnly(base))
        XCTAssertEqual(ConnectionState.base(source: base, paired: true, catalogError: nil), .connected(base))
    }

    /// Away from home Base does not answer: that is said, and the pairing stays what it is.
    func testBaseThatDoesNotAnswer() {
        XCTAssertEqual(
            ConnectionState.base(source: base, paired: true, catalogError: "timeout"), .unreachable("timeout"))
        XCTAssertEqual(
            ConnectionState.base(source: base, paired: false, catalogError: "timeout"), .unreachable("timeout"))
    }

    func testMapsOnlyText() {
        XCTAssertEqual(
            ConnectionState.mapsOnly(base).text, "◐ nur Karten – zum Senden den QR-Code in Base scannen")
        XCTAssertEqual(ConnectionState.connected(base).text, "● verbunden")
        XCTAssertEqual(ConnectionState.none.text, "○ nicht verbunden")
    }

    func testServerStates() {
        XCTAssertEqual(ConnectionState.server(source: "", error: nil), .none)
        XCTAssertEqual(ConnectionState.server(source: server, error: nil), .connected(server))
        XCTAssertEqual(ConnectionState.server(source: server, error: "timeout"), .unreachable("timeout"))
        // An error of an address that is gone says nothing.
        XCTAssertEqual(ConnectionState.server(source: "", error: "timeout"), .none)
    }
}
