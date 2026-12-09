import CoreLocation
import Foundation

/// When and how the cone at the position dot shows where the iPhone points.
enum HeadingCone {
    /// A compass less sure than this, in degrees, draws no cone.
    static let maxAccuracy = 30.0

    /// The heading to draw, in degrees from north; nil if the compass is not reliable.
    /// True north where it is known, magnetic north otherwise.
    static func degrees(trueHeading: Double, magneticHeading: Double, accuracy: Double) -> Double? {
        guard accuracy >= 0, accuracy <= maxAccuracy else { return nil }
        return trueHeading >= 0 ? trueHeading : magneticHeading
    }

    /// How far the cone turns on the screen, clockwise in degrees, 0..<360, on a map turned by `mapDirection`.
    static func rotation(heading: Double, mapDirection: Double) -> Double {
        let turn = (heading - mapDirection).truncatingRemainder(dividingBy: 360)
        let positive = turn < 0 ? turn + 360 : turn
        return positive >= 360 ? 0 : positive
    }

    /// The compass runs only while the map is on screen and shows the position dot.
    static func wanted(mapVisible: Bool, locating: Bool) -> Bool {
        mapVisible && locating
    }
}

/// Where the iPhone points: tells `onHeading` each new heading in degrees, nil
/// while it is not reliable. Replaced by `FakeHeading` in the simulator's tests.
@MainActor
protocol HeadingProviding: AnyObject {
    var onHeading: ((Double?) -> Void)? { get set }
    func start()
    func stop()
}

/// The compass of the iPhone, from its own `CLLocationManager`: the heading needs
/// no permission and no GPS of its own. Without a compass (simulator) nothing comes.
@MainActor
final class SystemHeading: NSObject, HeadingProviding, @preconcurrency CLLocationManagerDelegate {
    var onHeading: ((Double?) -> Void)?
    private let manager = CLLocationManager()

    override init() {
        super.init()
        manager.delegate = self
        manager.headingFilter = 3
    }

    func start() {
        guard CLLocationManager.headingAvailable() else { return }
        manager.startUpdatingHeading()
    }

    func stop() {
        manager.stopUpdatingHeading()
    }

    func locationManager(_ manager: CLLocationManager, didUpdateHeading newHeading: CLHeading) {
        onHeading?(
            HeadingCone.degrees(
                trueHeading: newHeading.trueHeading, magneticHeading: newHeading.magneticHeading,
                accuracy: newHeading.headingAccuracy))
    }

    /// No calibration screen over the map; an unreliable compass just draws no cone.
    func locationManagerShouldDisplayHeadingCalibration(_ manager: CLLocationManager) -> Bool {
        false
    }
}

/// A fixed heading for the UI tests (start argument `-fakeHeading <degrees>`),
/// as the simulator has no compass.
@MainActor
final class FakeHeading: HeadingProviding {
    var onHeading: ((Double?) -> Void)?
    private let degrees: Double

    init(degrees: Double) {
        self.degrees = degrees
    }

    func start() {
        onHeading?(degrees)
    }

    func stop() {}
}
