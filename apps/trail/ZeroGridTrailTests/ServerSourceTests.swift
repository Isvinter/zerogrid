import XCTest
@testable import ZeroGridTrail

/// The address of the map package server, beside the desktop's address.
final class ServerSourceTests: XCTestCase {
    private var sandbox: Sandbox!

    override func setUpWithError() throws {
        sandbox = try Sandbox()
    }

    override func tearDown() {
        sandbox.remove()
    }

    func testStoresTheServersAddressApartFromTheDesktops() throws {
        let core = sandbox.host.core
        XCTAssertEqual(try core.serverSource(), "")

        XCTAssertEqual(try core.setServerSource(source: "10.8.0.1:8770"), "http://10.8.0.1:8770/")

        XCTAssertEqual(try core.serverSource(), "http://10.8.0.1:8770/")
        // Routes, pairing and sending go to the desktop's address, which stays as it was.
        XCTAssertEqual(try core.catalogSource(), "")
    }

    func testBlankRemovesTheServersAddress() throws {
        let core = sandbox.host.core
        _ = try core.setServerSource(source: "10.8.0.1:8770")

        XCTAssertEqual(try core.setServerSource(source: "  "), "")

        XCTAssertEqual(try core.serverSource(), "")
    }

    #if DEBUG
    func testStartArgumentNamesTheServer() {
        let options = AppStart.Options(arguments: ["-selftest", "-serverSource", "http://127.0.0.1:8770/"])

        XCTAssertEqual(options.serverSource, "http://127.0.0.1:8770/")
        XCTAssertNil(options.catalogSource)
    }
    #endif

    func testBusyRegionSaysItIsBeingLoaded() {
        let busy = CoreError.Failed(code: "region_busy", message: "test")

        XCTAssertEqual(RegionTexts.error(busy), "Die Region wird gerade geladen.")
    }
}
