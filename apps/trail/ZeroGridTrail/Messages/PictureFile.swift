import ImageIO
import UIKit
import UniformTypeIdentifiers

/// The files of pictures in messages: prepares one to be sent and reads one to
/// be shown. Everything goes through ImageIO, which makes a smaller picture
/// without unpacking the whole one. Call it off the main thread.
enum PictureFile {
    /// The longest side of a reduced picture, in pixels.
    private static let maxPixel = 2048
    private static let quality = 0.85

    /// A picture ready to be sent, with its size as it is seen (upright).
    struct Prepared: Equatable {
        let url: URL
        let width: UInt32
        let height: UInt32
        /// Whether `url` is a working file, to be deleted once it was sent.
        let temporary: Bool
    }

    /// Prepares the picture at `source`. `full`: the file as it is. Otherwise a
    /// JPEG of at most 2048 pixels a side (never larger than the original),
    /// upright, on white where it was transparent, and without any metadata, so
    /// without the place it was taken. `not_a_picture` if ImageIO cannot read it.
    static func prepare(_ source: URL, full: Bool) throws -> Prepared {
        guard let picture = picture(at: source) else { throw notAPicture }
        if full {
            // A small one is enough to see that the pixels can be read.
            guard thumbnail(picture, maxPixel: 64) != nil else { throw notAPicture }
            return Prepared(
                url: source, width: UInt32(picture.width), height: UInt32(picture.height), temporary: false)
        }
        guard let image = thumbnail(picture, maxPixel: maxPixel) else { throw notAPicture }
        guard let data = jpeg(image) else { throw CocoaError(.fileWriteUnknown) }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).jpg")
        try data.write(to: url, options: .atomic)
        return Prepared(url: url, width: UInt32(image.width), height: UInt32(image.height), temporary: true)
    }

    /// The picture at `url`, upright and at most `maxPixel` a side; nil if there
    /// is none. The files of messages are called by their SHA-256, without an
    /// extension: ImageIO looks at the content, `UIImage(contentsOfFile:)` would
    /// need the name.
    static func image(at url: URL, maxPixel: Int) -> UIImage? {
        picture(at: url).flatMap { thumbnail($0, maxPixel: maxPixel) }.map { UIImage(cgImage: $0) }
    }

    private struct Picture {
        let source: CGImageSource
        let index: Int
        /// As it is seen: after the turn its orientation asks for.
        let width: Int
        let height: Int
    }

    /// Reads only the header.
    private static func picture(at url: URL) -> Picture? {
        let options = [kCGImageSourceShouldCache: false] as CFDictionary
        guard let source = CGImageSourceCreateWithURL(url as CFURL, options), CGImageSourceGetCount(source) > 0
        else { return nil }
        let index = CGImageSourceGetPrimaryImageIndex(source)
        guard let properties = CGImageSourceCopyPropertiesAtIndex(source, index, options) as? [CFString: Any],
              let width = (properties[kCGImagePropertyPixelWidth] as? NSNumber)?.intValue,
              let height = (properties[kCGImagePropertyPixelHeight] as? NSNumber)?.intValue,
              width > 0, height > 0
        else { return nil }
        // 5 to 8 lie on their side.
        let orientation = (properties[kCGImagePropertyOrientation] as? NSNumber)?.intValue ?? 1
        let turned = (5...8).contains(orientation)
        return Picture(
            source: source, index: index, width: turned ? height : width, height: turned ? width : height)
    }

    private static func thumbnail(_ picture: Picture, maxPixel: Int) -> CGImage? {
        let options = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: min(maxPixel, max(picture.width, picture.height)),
        ] as CFDictionary
        return CGImageSourceCreateThumbnailAtIndex(picture.source, picture.index, options)
    }

    /// `image` drawn on white, as a JPEG without metadata.
    private static func jpeg(_ image: CGImage) -> Data? {
        let frame = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(
                data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { return nil }
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(frame)
        context.draw(image, in: frame)
        let output = NSMutableData()
        guard let drawn = context.makeImage(),
              let destination = CGImageDestinationCreateWithData(output, UTType.jpeg.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(
            destination, drawn, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { return nil }
        return JPEGMetadata.removed(from: output as Data)
    }

    private static var notAPicture: CoreError {
        CoreError.Failed(code: "not_a_picture", message: "the file is not a readable picture")
    }
}
