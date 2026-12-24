import AVFoundation
import Foundation
import os

/// The tone the caller hears while it rings at the other one. It plays only while the call's audio
/// is active and leaves the audio session alone. By playing it also keeps Trail awake when the
/// phone is locked meanwhile.
@MainActor
final class Ringback {
    private nonisolated static let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "call")

    private var player: AVAudioPlayer?

    func start() {
        guard player == nil else { return }
        do {
            let player = try AVAudioPlayer(data: Self.wave)
            player.numberOfLoops = -1
            player.play()
            self.player = player
        } catch {
            let code = (error as NSError).code
            Self.log.notice("audio failed: ringback, code \(code)")
        }
    }

    func stop() {
        player?.stop()
        player = nil
    }

    nonisolated static let rate = 8000

    /// One round of the German ringback tone. Its second holds whole waves, so it begins and ends
    /// at zero, without a click.
    nonisolated static let samples: [Int16] = {
        let loudness = 0.15 * Double(Int16.max)
        let tone = (0..<rate).map { Int16(loudness * sin(2 * .pi * 425 * Double($0) / Double(rate))) }
        return tone + [Int16](repeating: 0, count: 4 * rate)
    }()

    /// The samples as a WAV file, the simplest form a player takes from memory.
    private static let wave: Data = {
        var data = Data()
        func add<T: FixedWidthInteger>(_ value: T) {
            withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) }
        }
        let size = UInt32(samples.count * 2)
        data.append(contentsOf: "RIFF".utf8)
        add(36 + size)
        data.append(contentsOf: "WAVEfmt ".utf8)
        add(UInt32(16))
        add(UInt16(1))  // plain samples
        add(UInt16(1))  // one channel
        add(UInt32(rate))
        add(UInt32(rate * 2))  // bytes a second
        add(UInt16(2))  // bytes a sample
        add(UInt16(16))  // bits a sample
        data.append(contentsOf: "data".utf8)
        add(size)
        samples.forEach(add)
        return data
    }()
}
