import SwiftUI
import UIKit

/// The camera in Trail: shows itself full screen and hands over each shot as
/// JPEG with what the camera tells about it; it stays open until `cancel`
/// ("Fertig"). Replaced with `-media-fakes`.
@MainActor
protocol CameraSource {
    var available: Bool { get }
    func view(capture: @escaping (_ jpeg: Data, _ metadata: [String: Any]) -> Void, cancel: @escaping () -> Void)
        -> AnyView
}

/// The zoom steps of the camera and the limits of a pinch.
enum CameraZoom {
    /// The buttons to offer: (label, zoom factor of the device). `switchOvers`: virtualDeviceSwitchOverVideoZoomFactors.
    static func steps(hasUltraWide: Bool, switchOvers: [Double]) -> [(label: String, factor: Double)] {
        guard let first = switchOvers.first else { return [("1×", 1)] }
        if !hasUltraWide { return [("1×", 1), (label(first), first)] }
        var steps: [(label: String, factor: Double)] = [("0,5×", 1), ("1×", first)]
        if switchOvers.count > 1 {
            steps.append((label(switchOvers[1] / first), switchOvers[1]))
        }
        return steps
    }

    /// Within what the device allows, and never beyond 10 × the wide lens (`wide`: its zoom factor).
    static func clamp(_ factor: Double, min: Double, max: Double, wide: Double) -> Double {
        Swift.min(Swift.max(factor, min), max, 10 * wide)
    }

    /// The zoom factor of the wide lens: 1 without an ultra-wide, else the first switch-over.
    static func wide(hasUltraWide: Bool, switchOvers: [Double]) -> Double {
        hasUltraWide ? switchOvers.first ?? 1 : 1
    }

    /// "3×": a magnification rounded to a whole number.
    private static func label(_ magnification: Double) -> String {
        "\(Int(magnification.rounded()))×"
    }
}

/// The controls over the camera's picture, shared by the camera and its stand-in.
struct CameraControls: View {
    /// Shots since the camera was opened.
    let shots: Int
    let front: Bool
    let canFlip: Bool
    /// A shot is handed over or the camera changes: shutter and switch wait.
    let busy: Bool
    let steps: [(label: String, factor: Double)]
    let zoom: Double
    let shoot: () -> Void
    let flip: () -> Void
    let chooseZoom: (Double) -> Void
    let done: () -> Void

    /// "3 Fotos"; empty before the first.
    static func countText(_ shots: Int) -> String {
        switch shots {
        case 0: ""
        case 1: "1 Foto"
        default: "\(shots) Fotos"
        }
    }

    /// The step the zoom stands at or beyond.
    private var selected: Int {
        steps.lastIndex { $0.factor <= zoom * 1.001 } ?? 0
    }

    var body: some View {
        VStack(spacing: ZG.Space.s4) {
            HStack {
                Spacer()
                if canFlip {
                    Button(action: flip) {
                        Image(systemName: "arrow.triangle.2.circlepath.camera")
                            .font(.system(size: 20, weight: .semibold))
                            .frame(width: 48, height: 48)
                            .background(Circle().fill(Color.white.opacity(0.2)))
                    }
                    .disabled(busy)
                    .accessibilityLabel("Kamera wechseln")
                    .accessibilityValue(front ? "vorne" : "hinten")
                    .accessibilityIdentifier("camera-flip")
                }
            }
            Spacer()
            HStack(spacing: ZG.Space.s2) {
                ForEach(steps.indices, id: \.self) { index in
                    let step = steps[index]
                    Button { chooseZoom(step.factor) } label: {
                        Text(step.label)
                            .font(.system(size: 13, weight: .semibold))
                            .monospacedDigit()
                            .foregroundStyle(index == selected ? ZG.Color.accent : Color.white)
                            .frame(width: 40, height: 40)
                            .background(Circle().fill(Color.black.opacity(0.5)))
                    }
                    .accessibilityIdentifier("camera-zoom-\(step.label)")
                }
            }
            ZStack {
                HStack {
                    Button("Fertig", action: done)
                        .font(.system(size: 17, weight: .semibold))
                        .accessibilityIdentifier("camera-cancel")
                    Spacer()
                    Text(Self.countText(shots))
                        .font(.system(size: 15, weight: .semibold))
                        .monospacedDigit()
                        .accessibilityIdentifier("camera-count")
                }
                Button(action: shoot) {
                    Circle()
                        .fill(Color.white)
                        .padding(ZG.Space.s2)
                        .overlay(Circle().stroke(Color.white, lineWidth: 4))
                        .frame(width: 72, height: 72)
                }
                .disabled(busy)
                .accessibilityLabel("Auslösen")
                .accessibilityIdentifier("camera-shutter")
            }
        }
        .buttonStyle(.plain)
        .foregroundStyle(Color.white)
        .padding(ZG.Space.s4)
    }
}

/// For the simulator, which has no camera: "Auslösen" hands over a fixed
/// picture, the front camera one in another colour.
struct FakeCamera: CameraSource {
    /// A photo of several MiB, for sending that can be cancelled while it runs.
    var large = false
    var available: Bool { true }

    func view(capture: @escaping (Data, [String: Any]) -> Void, cancel: @escaping () -> Void) -> AnyView {
        AnyView(FakeCaptureView(large: large, capture: capture, cancel: cancel))
    }
}

private struct FakeCaptureView: View {
    let large: Bool
    let capture: (Data, [String: Any]) -> Void
    let cancel: () -> Void
    @State private var shots = 0
    @State private var front = false

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            Image(systemName: "camera.viewfinder")
                .font(.system(size: 80))
                .foregroundStyle(Color.white)
            CameraControls(
                shots: shots, front: front, canFlip: true, busy: false,
                steps: CameraZoom.steps(hasUltraWide: false, switchOvers: []), zoom: 1,
                shoot: shoot, flip: { front.toggle() }, chooseZoom: { _ in }, done: cancel)
        }
        .environment(\.colorScheme, .dark)
    }

    private func shoot() {
        let jpeg = large ? MediaFakes.largeJPEG() : MediaFakes.jpeg(color: front ? .systemOrange : .systemTeal)
        shots += 1
        capture(jpeg, [:])
    }
}
