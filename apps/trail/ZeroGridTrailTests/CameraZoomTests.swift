import XCTest
@testable import ZeroGridTrail

final class CameraZoomTests: XCTestCase {
    private func assertSteps(
        _ steps: [(label: String, factor: Double)], _ labels: [String], _ factors: [Double],
        file: StaticString = #filePath, line: UInt = #line
    ) {
        XCTAssertEqual(steps.map(\.label), labels, file: file, line: line)
        XCTAssertEqual(steps.map(\.factor), factors, file: file, line: line)
    }

    /// One lens (and the front camera): only "1×".
    func testSingleLens() {
        assertSteps(CameraZoom.steps(hasUltraWide: false, switchOvers: []), ["1×"], [1])
    }

    /// Wide and tele: the tele's label is its switch-over.
    func testWideAndTele() {
        assertSteps(CameraZoom.steps(hasUltraWide: false, switchOvers: [2]), ["1×", "2×"], [1, 2])
    }

    /// With an ultra-wide the first switch-over is the wide lens.
    func testUltraWideAndWide() {
        assertSteps(CameraZoom.steps(hasUltraWide: true, switchOvers: [2]), ["0,5×", "1×"], [1, 2])
    }

    func testThreeLenses() {
        assertSteps(CameraZoom.steps(hasUltraWide: true, switchOvers: [2, 6]), ["0,5×", "1×", "3×"], [1, 2, 6])
    }

    func testClamp() {
        XCTAssertEqual(CameraZoom.clamp(0.3, min: 1, max: 30, wide: 1), 1)
        XCTAssertEqual(CameraZoom.clamp(50, min: 1, max: 123, wide: 2), 20, "at most 10 × the wide lens")
        XCTAssertEqual(CameraZoom.clamp(50, min: 1, max: 6, wide: 2), 6, "at most what the device allows")
    }
}
