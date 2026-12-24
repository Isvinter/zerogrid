import XCTest
@testable import ZeroGridTrail

final class RingbackTests: XCTestCase {
    func testOneSecondOnFourOff() {
        let samples = Ringback.samples
        let rate = Ringback.rate
        guard samples.count == 5 * rate else { return XCTFail("\(samples.count) samples") }
        let tone = samples[..<rate].map(Int.init)
        XCTAssertTrue(samples[rate...].allSatisfy { $0 == 0 }, "four seconds of silence")

        // 425 Hz: that many times a second it goes from below zero to above.
        let rises = zip(tone, tone.dropFirst()).filter { $0 <= 0 && $1 > 0 }.count
        XCTAssertEqual(rises, 425)
        // It sounds the whole second, and low.
        let parts = stride(from: 0, to: rate, by: rate / 10).map { tone[$0..<$0 + rate / 10].map(abs).max() ?? 0 }
        let loudest = Int(Int16.max) / 5
        XCTAssertTrue(parts.allSatisfy { $0 > loudest / 4 && $0 <= loudest }, "\(parts)")
        // No click where it begins and ends.
        XCTAssertLessThan(abs(tone[0]), loudest / 10)
        XCTAssertLessThan(abs(tone[rate - 1]), loudest / 2)
    }
}
