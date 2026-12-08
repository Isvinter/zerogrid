import XCTest
@testable import ZeroGridTrail

final class RegionRowTests: XCTestCase {
    func testInstalled() {
        XCTAssertEqual(
            RegionRow.installed(enabled: true, updateAvailable: false, downloading: false),
            RegionRowView(mark: nil, inRow: nil, actions: [.hide, .delete]))
        XCTAssertEqual(
            RegionRow.installed(enabled: false, updateAvailable: true, downloading: false),
            RegionRowView(mark: .hidden, inRow: nil, actions: [.update, .unhide, .delete]))
        XCTAssertEqual(
            RegionRow.installed(enabled: true, updateAvailable: true, downloading: false).mark,
            .updateAvailable)
    }

    func testInstalledWhileDownloading() {
        XCTAssertEqual(
            RegionRow.installed(enabled: true, updateAvailable: true, downloading: true),
            RegionRowView(mark: .updateAvailable, inRow: .cancel, actions: []))
    }

    func testOffered() {
        XCTAssertEqual(RegionRow.offered(downloading: false).actions, [.load])
        XCTAssertEqual(
            RegionRow.offered(downloading: true), RegionRowView(mark: nil, inRow: .cancel, actions: []))
    }

    func testMarkTexts() {
        XCTAssertEqual(RegionMark.hidden.text, "ausgeblendet")
        XCTAssertEqual(RegionMark.updateAvailable.text, "neuere Version verfügbar")
    }
}
