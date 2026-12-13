import XCTest
@testable import ZeroGridTrail

/// What a reduced picture must not carry along: every segment of a JPEG that holds metadata.
final class JPEGMetadataTests: XCTestCase {
    private func segment(_ marker: UInt8, _ payload: String) -> [UInt8] {
        let bytes = Array(payload.utf8)
        let length = bytes.count + 2
        return [0xFF, marker, UInt8(length >> 8), UInt8(length & 0xFF)] + bytes
    }

    private let start: [UInt8] = [0xFF, 0xD8]
    /// Pixel data holds bytes that look like a segment; they are no segment.
    private let scan: [UInt8] = [0xFF, 0xDA, 0, 2, 1, 0xFF, 0x00, 0xFF, 0xE1, 0, 4, 9, 9, 0xFF, 0xD9]

    func testTakesMetadataAndKeepsTheRest() {
        let jfif = segment(0xE0, "JFIF")
        let exif = segment(0xE1, "Exif GPS")
        let xmp = segment(0xE1, "http://ns.adobe.com/xap/1.0/")
        let profile = segment(0xE2, "ICC_PROFILE")
        let iptc = segment(0xED, "Photoshop 3.0")
        let colours = segment(0xEE, "Adobe")
        let comment = segment(0xFE, "Comment")
        let table = segment(0xDB, "table")
        let with = start + jfif + exif + xmp + profile + iptc + colours + comment + table + scan
        XCTAssertEqual(JPEGMetadata.removed(from: Data(with)),
                       Data(start + jfif + profile + colours + table + scan))
        // Nothing to take away: the same bytes.
        let without = Data(start + jfif + table + scan)
        XCTAssertEqual(JPEGMetadata.removed(from: without), without)
    }

    func testFillBytesBeforeAMarkerAndASliceOfData() {
        let table = segment(0xDB, "table")
        let with = Data([7, 7] + start + [0xFF, 0xFF] + segment(0xE1, "Exif") + table + scan)
        XCTAssertEqual(JPEGMetadata.removed(from: with.dropFirst(2)), Data(start + table + scan))
    }

    func testWhatIsNoWholeJPEGGivesNothing() {
        XCTAssertNil(JPEGMetadata.removed(from: Data()))
        XCTAssertNil(JPEGMetadata.removed(from: Data("text".utf8)))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start)))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start + [0xFF, 0xE1])))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start + [0xFF, 0xE1, 0, 1] + scan)))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start + [0xFF, 0xE1, 0x7F, 0xFF, 1, 2])))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start + [0xFF, 0xDB, 0x7F, 0xFF, 1, 2])))
        XCTAssertNil(JPEGMetadata.removed(from: Data(start + segment(0xDB, "table") + [1, 2, 3, 4, 5])))
    }
}
