import AVFoundation
import CoreMedia
import SwiftUI
import UIKit

/// Trail's own camera: it stays open after each shot until "Fertig" and hands
/// every shot over at once; zoom steps, pinch and the front camera.
struct CaptureCamera: CameraSource {
    var available: Bool { CameraSession.device(front: false) != nil }

    func view(capture: @escaping (Data, [String: Any]) -> Void, cancel: @escaping () -> Void) -> AnyView {
        AnyView(CaptureView(capture: capture, cancel: cancel))
    }
}

/// The picture of the camera full screen, the controls over it.
@MainActor
private struct CaptureView: View {
    let capture: (Data, [String: Any]) -> Void
    let cancel: () -> Void
    @StateObject private var camera = CameraSession()
    @Environment(\.scenePhase) private var scenePhase
    /// Nil until the camera is set up, and when there is none.
    @State private var lens: CameraLens?
    @State private var zoom: Double = 1
    @State private var front = false
    @State private var canFlip = true
    @State private var busy = false
    @State private var shots = 0
    /// The picture darkens for a moment at each shot.
    @State private var dark = false
    /// The zoom when the pinch began.
    @State private var pinchStart: Double?
    /// The camera did not start, or its session stopped with an error.
    @State private var broken = false
    /// The last shot failed; the text goes after a while or with the next good shot.
    @State private var shotFailed = false
    /// Counts failed shots, so only the timer of the last one clears the text.
    @State private var failures = 0

    /// What went wrong, in German; nil while all is well.
    private var message: String? {
        if broken { return "Die Kamera lässt sich nicht starten." }
        if shotFailed { return "Das Foto ist nicht gelungen." }
        return nil
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            CameraPreview(session: camera.session, front: front, ready: lens != nil)
                .overlay(Color.black.opacity(dark ? 0.85 : 0))
                .ignoresSafeArea()
            Color.clear
                .contentShape(Rectangle())
                .gesture(pinch)
            if let message {
                Text(message)
                    .font(.system(size: 17, weight: .semibold))
                    .multilineTextAlignment(.center)
                    .foregroundStyle(Color.white)
                    .padding(ZG.Space.s4)
                    .allowsHitTesting(false)
                    .accessibilityIdentifier("camera-message")
            }
            CameraControls(
                shots: shots, front: front, canFlip: canFlip && !broken, busy: busy || lens == nil || broken,
                steps: lens?.steps ?? CameraZoom.steps(hasUltraWide: false, switchOvers: []), zoom: zoom,
                shoot: shoot, flip: flip, chooseZoom: setZoom, done: cancel)
        }
        .environment(\.colorScheme, .dark)
        .onAppear {
            // The orientation of the iPhone goes into each photo.
            UIDevice.current.beginGeneratingDeviceOrientationNotifications()
            // A session that dies says so; one that runs again (next `.active`) clears it.
            camera.onRunning = { running in broken = !running }
            camera.start()
            Task { @MainActor in
                let lens = await camera.configure(front: false)
                self.lens = lens
                zoom = lens?.wide ?? 1
                if lens == nil { broken = true }
            }
        }
        .onDisappear {
            camera.onRunning = nil
            camera.stop()
            UIDevice.current.endGeneratingDeviceOrientationNotifications()
        }
        // The camera runs only while it can be seen.
        .onChange(of: scenePhase) { phase in
            switch phase {
            case .background: camera.stop()
            case .active: camera.start()
            default: break
            }
        }
    }

    private var pinch: some Gesture {
        MagnificationGesture()
            .onChanged { scale in
                let start = pinchStart ?? zoom
                pinchStart = start
                setZoom(start * Double(scale))
            }
            .onEnded { _ in pinchStart = nil }
    }

    private func setZoom(_ factor: Double) {
        guard let lens else { return }
        zoom = CameraZoom.clamp(factor, min: lens.min, max: lens.max, wide: lens.wide)
        camera.zoom(to: zoom)
    }

    /// The shutter waits until the photo is handed over.
    private func shoot() {
        guard !busy else { return }
        busy = true
        dark = true
        let orientation = UIDevice.current.orientation
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 100_000_000)
            withAnimation(.easeIn(duration: 0.2)) { dark = false }
        }
        Task { @MainActor in
            if let shot = await camera.capture(orientation: orientation) {
                shots += 1
                shotFailed = false
                capture(shot.jpeg, shot.metadata)
            } else {
                showShotFailed()
            }
            busy = false
        }
    }

    /// "Das Foto ist nicht gelungen." for about three seconds; the shutter stays usable.
    private func showShotFailed() {
        shotFailed = true
        failures += 1
        let mark = failures
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 3_000_000_000)
            if failures == mark { shotFailed = false }
        }
    }

    /// Front or back; without the other camera the button goes.
    private func flip() {
        guard !busy else { return }
        busy = true
        let wanted = !front
        Task { @MainActor in
            if let lens = await camera.configure(front: wanted) {
                self.lens = lens
                front = wanted
                zoom = lens.wide
            } else {
                canFlip = false
            }
            busy = false
        }
    }
}

/// What the controls need of the camera in use.
struct CameraLens {
    let steps: [(label: String, factor: Double)]
    /// The zoom factors the device allows.
    let min: Double
    let max: Double
    /// The zoom factor of the wide lens ("1×").
    let wide: Double
}

/// A shot: the JPEG and what the camera tells about it.
struct CameraShot: @unchecked Sendable {
    let jpeg: Data
    let metadata: [String: Any]
}

/// Owns the capture session; all of AVFoundation is here. Its state is only
/// touched on `queue`, which also starts and stops the session (that blocks).
/// No audio: a voice note or the recording may run meanwhile.
final class CameraSession: NSObject, ObservableObject, AVCapturePhotoCaptureDelegate, @unchecked Sendable {
    let session = AVCaptureSession()
    private let output = AVCapturePhotoOutput()
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.camera")
    private var input: AVCaptureDeviceInput?
    /// The preset and the output are set.
    private var prepared = false
    /// The view shows: the session should run.
    private var wanted = false
    /// Shots asked for and not yet handed over, by the id of their settings.
    private var pending: [Int64: CheckedContinuation<CameraShot?, Never>] = [:]
    /// Told on the main actor: false when the session stopped with an error, true when it runs (again).
    /// Set and read on the main actor only.
    var onRunning: (@MainActor (Bool) -> Void)?
    private var observers: [NSObjectProtocol] = []

    override init() {
        super.init()
        let center = NotificationCenter.default
        for (name, running) in [
            (AVCaptureSession.runtimeErrorNotification, false), (AVCaptureSession.didStartRunningNotification, true),
        ] {
            observers.append(
                center.addObserver(forName: name, object: session, queue: nil) { [weak self] _ in
                    Task { @MainActor in self?.onRunning?(running) }
                })
        }
    }

    deinit {
        for observer in observers {
            NotificationCenter.default.removeObserver(observer)
        }
    }

    /// The back camera, a virtual one of several lenses if there is; or the front camera.
    static func device(front: Bool) -> AVCaptureDevice? {
        if front {
            return AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .front)
        }
        let types: [AVCaptureDevice.DeviceType] = [
            .builtInTripleCamera, .builtInDualWideCamera, .builtInDualCamera, .builtInWideAngleCamera,
        ]
        let found = AVCaptureDevice.DiscoverySession(deviceTypes: types, mediaType: .video, position: .back).devices
        for type in types {
            if let device = found.first(where: { $0.deviceType == type }) { return device }
        }
        return nil
    }

    func start() {
        queue.async {
            self.wanted = true
            if self.input != nil, !self.session.isRunning { self.session.startRunning() }
        }
    }

    /// Stops the session; a shot still on its way is finished first.
    func stop() {
        queue.async {
            self.wanted = false
            self.stopIfIdle()
        }
    }

    /// Uses the front or the back camera; nil (and the camera so far stays) if there is none.
    func configure(front: Bool) async -> CameraLens? {
        await withCheckedContinuation { done in
            queue.async {
                let lens = self.setUp(front: front)
                if self.wanted, self.input != nil, !self.session.isRunning { self.session.startRunning() }
                done.resume(returning: lens)
            }
        }
    }

    /// `factor` within what the device allows.
    func zoom(to factor: Double) {
        queue.async {
            guard let device = self.input?.device else { return }
            self.setZoom(factor, on: device)
        }
    }

    /// Takes a photo; nil if that fails. `orientation`: how the iPhone is held, for the EXIF.
    func capture(orientation: UIDeviceOrientation) async -> CameraShot? {
        let videoOrientation = Self.videoOrientation(orientation)
        return await withCheckedContinuation { done in
            queue.async { self.shoot(videoOrientation, done: done) }
        }
    }

    // MARK: On `queue`

    private func setUp(front: Bool) -> CameraLens? {
        guard let device = Self.device(front: front), let newInput = try? AVCaptureDeviceInput(device: device)
        else { return nil }
        let installed = install(newInput)
        // After the commit the format is the one of the preset: full resolution of the
        // camera now attached (the new one, or the old one if the swap failed).
        if let attached = input?.device, let largest = Self.largest(attached.activeFormat.supportedMaxPhotoDimensions) {
            output.maxPhotoDimensions = largest
        }
        guard installed else { return nil }
        // The front camera's picture is mirrored on screen, the photo not (like the Camera app).
        if let connection = output.connection(with: .video), connection.isVideoMirroringSupported {
            connection.automaticallyAdjustsVideoMirroring = false
            connection.isVideoMirrored = false
        }
        let ultraWide = device.constituentDevices.contains { $0.deviceType == .builtInUltraWideCamera }
        let switchOvers = device.virtualDeviceSwitchOverVideoZoomFactors.map(\.doubleValue)
        let wide = CameraZoom.wide(hasUltraWide: ultraWide, switchOvers: switchOvers)
        setZoom(wide, on: device)
        return CameraLens(
            steps: CameraZoom.steps(hasUltraWide: ultraWide, switchOvers: switchOvers),
            min: Double(device.minAvailableVideoZoomFactor), max: Double(device.maxAvailableVideoZoomFactor),
            wide: wide)
    }

    /// Puts `newInput` in place of the camera so far; false (and the old one stays) if it cannot.
    private func install(_ newInput: AVCaptureDeviceInput) -> Bool {
        // The output must never hold dimensions the attached camera does not list: before the
        // swap it goes down to the smallest the old camera lists, one the new one lists too if
        // there is such; `setUp` raises it again after the commit.
        if let old = input?.device {
            let oldSizes = old.activeFormat.supportedMaxPhotoDimensions
            let newSizes = newInput.device.activeFormat.supportedMaxPhotoDimensions
            let shared = oldSizes.filter { size in newSizes.contains { $0.width == size.width && $0.height == size.height } }
            if let safe = Self.smallest(shared) ?? Self.smallest(oldSizes) { output.maxPhotoDimensions = safe }
        }
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        if !prepared {
            session.automaticallyConfiguresApplicationAudioSession = false
            session.sessionPreset = .photo
            guard session.canAddOutput(output) else { return false }
            session.addOutput(output)
            prepared = true
        }
        if let old = input { session.removeInput(old) }
        guard session.canAddInput(newInput) else {
            if let old = input, session.canAddInput(old) { session.addInput(old) }
            return false
        }
        session.addInput(newInput)
        input = newInput
        return true
    }

    private static func smallest(_ sizes: [CMVideoDimensions]) -> CMVideoDimensions? {
        sizes.min { area($0) < area($1) }
    }

    private static func largest(_ sizes: [CMVideoDimensions]) -> CMVideoDimensions? {
        sizes.max { area($0) < area($1) }
    }

    private static func area(_ size: CMVideoDimensions) -> Int64 { Int64(size.width) * Int64(size.height) }

    private func setZoom(_ factor: Double, on device: AVCaptureDevice) {
        let clamped = min(max(CGFloat(factor), device.minAvailableVideoZoomFactor), device.maxAvailableVideoZoomFactor)
        do {
            try device.lockForConfiguration()
            device.videoZoomFactor = clamped
            device.unlockForConfiguration()
        } catch {
            // Another app holds the camera: the zoom stays.
        }
    }

    private func shoot(_ orientation: AVCaptureVideoOrientation, done: CheckedContinuation<CameraShot?, Never>) {
        guard session.isRunning, let connection = output.connection(with: .video), connection.isActive else {
            return done.resume(returning: nil)
        }
        if connection.isVideoOrientationSupported { connection.videoOrientation = orientation }
        let settings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
        if output.supportedFlashModes.contains(.off) { settings.flashMode = .off }
        if output.maxPhotoDimensions.width > 0 { settings.maxPhotoDimensions = output.maxPhotoDimensions }
        pending[settings.uniqueID] = done
        output.capturePhoto(with: settings, delegate: self)
    }

    /// Hands the shot over once; the first word for it counts.
    private func finish(_ id: Int64, with shot: CameraShot?) {
        guard let done = pending.removeValue(forKey: id) else { return }
        done.resume(returning: shot)
        stopIfIdle()
    }

    private func stopIfIdle() {
        if !wanted, pending.isEmpty, session.isRunning { session.stopRunning() }
    }

    // MARK: AVCapturePhotoCaptureDelegate, on a queue of AVFoundation

    func photoOutput(_ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto, error: Error?) {
        let id = photo.resolvedSettings.uniqueID
        let jpeg = error == nil ? photo.fileDataRepresentation() : nil
        let shot = jpeg.map { CameraShot(jpeg: $0, metadata: photo.metadata) }
        queue.async { self.finish(id, with: shot) }
    }

    /// Always the last word on a shot: one that failed before it was processed ends here.
    func photoOutput(
        _ output: AVCapturePhotoOutput, didFinishCaptureFor resolvedSettings: AVCaptureResolvedPhotoSettings,
        error: Error?
    ) {
        let id = resolvedSettings.uniqueID
        queue.async { self.finish(id, with: nil) }
    }

    /// The EXIF orientation follows how the iPhone is held; flat or unknown counts as upright.
    static func videoOrientation(_ device: UIDeviceOrientation) -> AVCaptureVideoOrientation {
        switch device {
        case .portraitUpsideDown: .portraitUpsideDown
        case .landscapeLeft: .landscapeRight
        case .landscapeRight: .landscapeLeft
        default: .portrait
        }
    }
}

/// The live picture of the session.
private struct CameraPreview: UIViewRepresentable {
    let session: AVCaptureSession
    /// Changes when the camera changes, so the picture is turned anew.
    let front: Bool
    let ready: Bool

    func makeUIView(context: Context) -> PreviewView {
        let view = PreviewView()
        view.backgroundColor = .black
        view.isUserInteractionEnabled = false
        view.previewLayer?.videoGravity = .resizeAspectFill
        view.previewLayer?.session = session
        return view
    }

    func updateUIView(_ view: PreviewView, context: Context) {
        view.setNeedsLayout()
    }
}

private final class PreviewView: UIView {
    override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }

    var previewLayer: AVCaptureVideoPreviewLayer? { layer as? AVCaptureVideoPreviewLayer }

    /// The picture stands upright however the screen is turned.
    override func layoutSubviews() {
        super.layoutSubviews()
        guard let connection = previewLayer?.connection, connection.isVideoOrientationSupported,
              let interface = window?.windowScene?.interfaceOrientation
        else { return }
        switch interface {
        case .landscapeLeft: connection.videoOrientation = .landscapeLeft
        case .landscapeRight: connection.videoOrientation = .landscapeRight
        case .portraitUpsideDown: connection.videoOrientation = .portraitUpsideDown
        default: connection.videoOrientation = .portrait
        }
    }
}
