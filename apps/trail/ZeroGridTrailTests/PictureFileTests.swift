import ImageIO
import UIKit
import UniformTypeIdentifiers
import XCTest
@testable import ZeroGridTrail

/// Pictures on their way into a message: size, turn, transparency and what must not go along.
final class PictureFileTests: XCTestCase {
    private var folder: URL!
    /// Working files `prepare` made.
    private var made: [URL] = []

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("PictureFileTests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDown() {
        for url in made { try? FileManager.default.removeItem(at: url) }
        if let folder { try? FileManager.default.removeItem(at: folder) }
        made = []
    }

    // MARK: - Pictures

    /// The place and time of `withPlace`.
    private let place: [CFString: Any] = [
        kCGImagePropertyExifDictionary: [
            kCGImagePropertyExifDateTimeOriginal: "2026:11:29 10:05:00",
            kCGImagePropertyExifOffsetTimeOriginal: "+01:00",
        ] as [CFString: Any],
        kCGImagePropertyGPSDictionary: [
            kCGImagePropertyGPSLatitude: 47.58, kCGImagePropertyGPSLatitudeRef: "N",
            kCGImagePropertyGPSLongitude: 11.56, kCGImagePropertyGPSLongitudeRef: "E",
        ] as [CFString: Any],
        kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFModel: "TestCamera"] as [CFString: Any],
    ]

    /// A picture whose left half is `left` and whose right half is blue, as its
    /// pixels are stored (before any turn).
    private func write(
        _ name: String, width: Int, height: Int, type: UTType = .jpeg, left: UIColor = .red,
        properties: [CFString: Any] = [:]
    ) throws -> URL {
        let context = try XCTUnwrap(CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.setFillColor(left.cgColor)
        context.fill(CGRect(x: 0, y: 0, width: width / 2, height: height))
        context.setFillColor(UIColor.blue.cgColor)
        context.fill(CGRect(x: width / 2, y: 0, width: width - width / 2, height: height))
        let image = try XCTUnwrap(context.makeImage())
        let url = folder.appendingPathComponent(name)
        let destination = try XCTUnwrap(
            CGImageDestinationCreateWithURL(url as CFURL, type.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(destination, image, properties as CFDictionary)
        XCTAssertTrue(CGImageDestinationFinalize(destination))
        return url
    }

    private func reduce(_ url: URL) throws -> PictureFile.Prepared {
        let prepared = try PictureFile.prepare(url, full: false)
        made.append(prepared.url)
        return prepared
    }

    private func properties(_ url: URL) throws -> [CFString: Any] {
        let source = try XCTUnwrap(CGImageSourceCreateWithURL(url as CFURL, nil))
        return try XCTUnwrap(CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])
    }

    /// Width and height of the pixels in the file.
    private func size(_ url: URL) throws -> [Int] {
        let found = try properties(url)
        return [kCGImagePropertyPixelWidth, kCGImagePropertyPixelHeight]
            .compactMap { (found[$0] as? NSNumber)?.intValue }
    }

    /// Red, green and blue (0 to 255) at `x`, `y` from the top left, as the pixels are stored.
    private func colour(_ image: CGImage, x: Int, y: Int) throws -> [Int] {
        let pixel = try XCTUnwrap(image.cropping(to: CGRect(x: x, y: y, width: 1, height: 1)))
        var bytes = [UInt8](repeating: 0, count: 4)
        try bytes.withUnsafeMutableBytes { buffer in
            let context = try XCTUnwrap(CGContext(
                data: buffer.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
            context.draw(pixel, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        return bytes.prefix(3).map(Int.init)
    }

    private func colour(_ url: URL, x: Int, y: Int) throws -> [Int] {
        let source = try XCTUnwrap(CGImageSourceCreateWithURL(url as CFURL, nil))
        return try colour(try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil)), x: x, y: y)
    }

    private func assertRed(_ colour: [Int], line: UInt = #line) {
        XCTAssertTrue(colour[0] > 180 && colour[1] < 90 && colour[2] < 90, "\(colour)", line: line)
    }

    private func assertBlue(_ colour: [Int], line: UInt = #line) {
        XCTAssertTrue(colour[2] > 180 && colour[0] < 90 && colour[1] < 90, "\(colour)", line: line)
    }

    private func assertNotAPicture(_ url: URL, full: Bool, line: UInt = #line) {
        XCTAssertThrowsError(try PictureFile.prepare(url, full: full), line: line) { error in
            guard case CoreError.Failed(let code, _) = error else { return XCTFail("\(error)", line: line) }
            XCTAssertEqual(code, "not_a_picture", line: line)
        }
    }

    /// The original says when and where it was taken, the reduced file says nothing at all.
    private func assertLosesItsPlace(_ original: URL, line: UInt = #line) throws {
        let before = PhotoMetadata.read(original)
        XCTAssertNotNil(before.timeMs, line: line)
        XCTAssertEqual(try XCTUnwrap(before.lat, line: line), 47.58, accuracy: 1e-4, line: line)
        XCTAssertEqual(try XCTUnwrap(before.lon, line: line), 11.56, accuracy: 1e-4, line: line)

        try assertNoMetadata(try reduce(original).url, line: line)
    }

    private func assertNoMetadata(_ url: URL, line: UInt = #line) throws {
        let after = PhotoMetadata.read(url)
        XCTAssertNil(after.timeMs, line: line)
        XCTAssertNil(after.lat, line: line)
        XCTAssertNil(after.lon, line: line)
        let bytes = try Data(contentsOf: url)
        for word in ["Exif\0\0", "http://ns.adobe.com/xap/", "Photoshop 3.0", "TestCamera", "2026:11:29"] {
            XCTAssertNil(bytes.range(of: Data(word.utf8)), word, line: line)
        }
    }

    /// The names of the JPEGs in the folder `prepare` writes to.
    private func workingFiles() throws -> Set<String> {
        let names = try FileManager.default.contentsOfDirectory(atPath: FileManager.default.temporaryDirectory.path)
        return Set(names.filter { $0.hasSuffix(".jpg") })
    }

    // MARK: - Tests

    func testScalesDownNeverUp() throws {
        let large = try reduce(try write("large.jpg", width: 4000, height: 3000))
        XCTAssertEqual([large.width, large.height], [2048, 1536])
        XCTAssertEqual(try size(large.url), [2048, 1536])
        XCTAssertTrue(large.temporary)

        let small = try reduce(try write("small.jpg", width: 800, height: 600))
        XCTAssertEqual([small.width, small.height], [800, 600])
        XCTAssertEqual(try size(small.url), [800, 600])
        XCTAssertNotEqual(small.url, large.url)
    }

    /// Far wider than high: the long side counts, and nothing is enlarged.
    func testScalesAPanorama() throws {
        let wide = try reduce(try write("wide.jpg", width: 12_000, height: 500))
        XCTAssertEqual(wide.width, 2048)
        // 500 * 2048 / 12000 = 85.3; which way ImageIO rounds is up to it.
        XCTAssertTrue((85...86).contains(wide.height), "\(wide.height)")
        XCTAssertEqual(try size(wide.url), [Int(wide.width), Int(wide.height)])

        let narrow = try reduce(try write("narrow.jpg", width: 2000, height: 80))
        XCTAssertEqual([narrow.width, narrow.height], [2000, 80])
        XCTAssertEqual(try size(narrow.url), [2000, 80])
    }

    func testTurnsUpright() throws {
        let original = try write(
            "turned.jpg", width: 800, height: 600, properties: [kCGImagePropertyOrientation: 6])
        let prepared = try reduce(original)
        XCTAssertEqual([prepared.width, prepared.height], [600, 800])
        XCTAssertEqual(try size(prepared.url), [600, 800])
        let orientation = try properties(prepared.url)[kCGImagePropertyOrientation] as? NSNumber
        XCTAssertEqual(orientation?.intValue ?? 1, 1)
        // Orientation 6 is shown turned clockwise: what is stored left is seen at the top.
        assertRed(try colour(prepared.url, x: 300, y: 100))
        assertBlue(try colour(prepared.url, x: 300, y: 700))
    }

    func testHEICLosesItsPlace() throws {
        let types = CGImageDestinationCopyTypeIdentifiers() as? [String] ?? []
        try XCTSkipUnless(types.contains(UTType.heic.identifier), "no HEIC encoder here")
        try assertLosesItsPlace(
            try write("place.heic", width: 800, height: 600, type: .heic, properties: place))
    }

    func testJPEGLosesItsPlace() throws {
        try assertLosesItsPlace(try write("place.jpg", width: 800, height: 600, properties: place))
    }

    func testFullIsTheSameFile() throws {
        var turned = place
        turned[kCGImagePropertyOrientation] = 6
        let original = try write("full.jpg", width: 4000, height: 3000, properties: turned)
        let bytes = try Data(contentsOf: original)
        let prepared = try PictureFile.prepare(original, full: true)
        XCTAssertEqual(
            prepared, PictureFile.Prepared(url: original, width: 3000, height: 4000, temporary: false))
        XCTAssertEqual(try Data(contentsOf: prepared.url), bytes)
    }

    func testTransparencyBecomesWhite() throws {
        let prepared = try reduce(try write("clear.png", width: 400, height: 300, type: .png, left: .clear))
        let left = try colour(prepared.url, x: 100, y: 150)
        XCTAssertTrue(left.allSatisfy { $0 > 245 }, "\(left)")
        assertBlue(try colour(prepared.url, x: 300, y: 150))
    }

    func testATextFileIsNoPicture() throws {
        let text = folder.appendingPathComponent("text.jpg")
        try Data("This is no picture.".utf8).write(to: text)
        let empty = folder.appendingPathComponent("empty.jpg")
        try Data().write(to: empty)
        for url in [text, empty, folder.appendingPathComponent("missing.jpg")] {
            assertNotAPicture(url, full: false)
            assertNotAPicture(url, full: true)
            XCTAssertNil(PictureFile.image(at: url, maxPixel: 800))
        }
    }

    /// A JPEG that ends in its middle: whether ImageIO still reads a part of it is not known.
    /// Either it is refused and leaves no file, or what goes out is a picture without metadata.
    func testATruncatedJPEG() throws {
        let whole = try Data(contentsOf: try write("whole.jpg", width: 800, height: 600, properties: place))
        let half = folder.appendingPathComponent("half.jpg")
        try whole.prefix(whole.count / 2).write(to: half)
        let before = try workingFiles()
        do {
            let prepared = try reduce(half)
            print("testATruncatedJPEG: read, \(prepared.width) x \(prepared.height)")
            XCTAssertEqual(try workingFiles().subtracting(before), [prepared.url.lastPathComponent])
            XCTAssertEqual(try size(prepared.url), [Int(prepared.width), Int(prepared.height)])
            XCTAssertNotNil(PictureFile.image(at: prepared.url, maxPixel: 800))
            try assertNoMetadata(prepared.url)
        } catch CoreError.Failed(let code, _) {
            print("testATruncatedJPEG: refused, \(code)")
            XCTAssertEqual(code, "not_a_picture")
            XCTAssertEqual(try workingFiles(), before)
        }
    }

    func testReadsAFileWithoutExtension() throws {
        let file = try write(
            String(repeating: "a1", count: 32), width: 800, height: 600, properties: [kCGImagePropertyOrientation: 6])
        let image = try XCTUnwrap(PictureFile.image(at: file, maxPixel: 400)?.cgImage)
        XCTAssertEqual([image.width, image.height], [300, 400])
        assertRed(try colour(image, x: 150, y: 50))
        // Not enlarged.
        let whole = try XCTUnwrap(PictureFile.image(at: file, maxPixel: 2000)?.cgImage)
        XCTAssertEqual([whole.width, whole.height], [600, 800])
        XCTAssertEqual(try reduce(file).width, 600)
    }
}
