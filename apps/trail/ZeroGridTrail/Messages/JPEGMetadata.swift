import Foundation

/// Takes the metadata out of a JPEG without touching the picture. ImageIO
/// writes an EXIF block of its own into every JPEG it makes; a picture that is
/// sent reduced carries none at all.
enum JPEGMetadata {
    /// APP1 (EXIF with GPS and TIFF, XMP), APP13 (IPTC) and comments.
    private static let metadata: Set<UInt8> = [0xE1, 0xED, 0xFE]
    private static let startOfScan: UInt8 = 0xDA

    /// `jpeg` without its metadata segments; nil if it is no whole JPEG up to
    /// its pixel data.
    static func removed(from jpeg: Data) -> Data? {
        let bytes = [UInt8](jpeg)
        guard bytes.starts(with: [0xFF, 0xD8]) else { return nil }
        var kept = Data(bytes[..<2])
        var at = 2
        while at + 3 < bytes.count {
            guard bytes[at] == 0xFF else { return nil }
            let marker = bytes[at + 1]
            if marker == 0xFF {
                // A fill byte before the marker.
                at += 1
                continue
            }
            if marker == startOfScan {
                kept.append(contentsOf: bytes[at...])
                return kept
            }
            let length = Int(bytes[at + 2]) << 8 | Int(bytes[at + 3])
            let end = at + 2 + length
            guard length >= 2, end <= bytes.count else { return nil }
            if !metadata.contains(marker) { kept.append(contentsOf: bytes[at..<end]) }
            at = end
        }
        return nil
    }
}
