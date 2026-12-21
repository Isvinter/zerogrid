import Combine
import CoreLocation
import XCTest
@testable import ZeroGridTrail

@MainActor
final class RecordingControllerTests: XCTestCase {
    private var sandbox: Sandbox!
    private var manager: FakeLocationManager!
    private var defaults: UserDefaults!
    private let suite = "RecordingControllerTests"

    override func setUp() async throws {
        sandbox = try Sandbox()
        manager = FakeLocationManager()
        UserDefaults().removePersistentDomain(forName: suite)
        defaults = UserDefaults(suiteName: suite)
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        sandbox.remove()
    }

    private func controller(host: CoreHost? = nil) -> (RecordingController, LocationService) {
        let host = host ?? sandbox.host
        let location = LocationService(core: host.core, manager: manager)
        let recording = RecordingController(
            core: host.core, location: location, changes: host.recordingChanges, defaults: defaults)
        return (recording, location)
    }

    func testStartRequiresLocationAndStopReleasesIt() throws {
        let (recording, location) = controller()
        XCTAssertFalse(manager.updating)

        recording.start(activity: "other")
        XCTAssertEqual(recording.info.phase, "recording")
        XCTAssertTrue(manager.updating)
        XCTAssertTrue(manager.allowsBackgroundLocationUpdates)

        // At a walking pace: the core drops jumps too fast for the activity.
        manager.deliver(FakeLocationManager.walk(count: 200, step: 0.00001))
        location.drain()
        recording.stop()
        let track = try XCTUnwrap(recording.ended)
        XCTAssertGreaterThan(track.distanceM, 100)
        XCTAssertEqual(recording.info.phase, "idle")
        XCTAssertFalse(manager.updating)
        XCTAssertFalse(manager.allowsBackgroundLocationUpdates)
    }

    /// The map's GPS stays on when the recording ends.
    func testStopKeepsTheMapsLocation() {
        let (recording, location) = controller()
        location.require(.map)
        recording.start(activity: "other")
        recording.stop()
        XCTAssertTrue(manager.updating)
    }

    func testPauseAndResume() {
        let (recording, _) = controller()
        recording.start(activity: "other")
        recording.pause()
        XCTAssertTrue(recording.paused)
        recording.resume()
        XCTAssertEqual(recording.info.phase, "recording")
        recording.stop()
    }

    /// News of an ended recording that arrives late changes nothing.
    func testLateNewsOfAnEndedRecordingIsDropped() {
        let changes = PassthroughSubject<RecordingInfo, Never>()
        let overlay = TrackOverlay(mapView: .init(frame: .zero))
        let location = LocationService(core: sandbox.host.core, manager: manager)
        let recording = RecordingController(
            core: sandbox.host.core, location: location, changes: changes.eraseToAnyPublisher(), overlay: overlay,
            defaults: defaults)
        recording.start(activity: "other")
        let id = recording.info.trackId
        recording.stop()
        changes.send(RecordingInfo(
            phase: "recording", trackId: id, activity: "bike", resting: false, distanceM: 10, movingS: 1, elapsedS: 1, ascentM: nil,
            appended: [LineVertex(segment: 0, lat: 47.5, lon: 11.5), LineVertex(segment: 0, lat: 47.6, lon: 11.5)]))
        XCTAssertEqual(recording.info.phase, "idle")
        XCTAssertTrue(overlay.recording.isEmpty)
    }

    func testNames() {
        // 2026-11-24 10:05 in Berlin.
        let started: Int64 = 1_795_511_100_000
        let time = DateFormatter()
        time.dateFormat = "yyyy-MM-dd HH:mm"
        let start = time.string(from: Date(timeIntervalSince1970: 1_795_511_100))
        XCTAssertEqual(RecordingController.name(startedMs: started, activity: "other"), start)
        XCTAssertEqual(RecordingController.name(startedMs: started, activity: "bike"), "\(start) Rad")
        XCTAssertEqual(RecordingController.name(startedMs: started, activity: "longboard"), "\(start) Longboard")
        XCTAssertEqual(RecordingController.name(startedMs: started, activity: "ski_tour"), "\(start) Skitour")
    }

    func testLongboardIsOfferedAfterTheBikes() {
        XCTAssertEqual(Activity.all.firstIndex(of: "longboard"), Activity.all.firstIndex(of: "bike").map { $0 + 1 })
        XCTAssertEqual(Activity.name("longboard"), "Longboard")
        XCTAssertEqual(PlanTexts.profile("longboard"), "Longboard")
        XCTAssertEqual(
            PlanTexts.profileOrder.firstIndex(of: "longboard"),
            PlanTexts.profileOrder.firstIndex(of: "road_bike").map { $0 + 1 }
        )
    }

    private func recordWalk(
        _ recording: RecordingController, _ location: LocationService, activity: String = "other"
    ) throws -> TrackSummary {
        recording.start(activity: activity)
        manager.deliver(FakeLocationManager.walk(count: 60, step: 0.00001))
        location.drain()
        recording.stop()
        return try XCTUnwrap(recording.ended)
    }

    /// Ended, the track is stored and named after the activity it started with.
    func testSaveKeepsTheStartActivity() throws {
        let (recording, location) = controller()
        var changed = 0
        recording.onTracksChanged = { changed += 1 }
        let track = try recordWalk(recording, location, activity: "hike")
        XCTAssertEqual(track.activity, "hike")
        let stored = try XCTUnwrap(sandbox.host.core.listTracks().first)
        XCTAssertEqual(stored.name, RecordingController.name(startedMs: track.startedMs, activity: "hike"))

        recording.save(name: recording.proposedName, load: "")
        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.activity, "hike")
        XCTAssertEqual(changed, 2)
    }

    func testSaveWithAName() throws {
        let (recording, location) = controller()
        let track = try recordWalk(recording, location)
        XCTAssertEqual(recording.proposedName, RecordingController.name(startedMs: track.startedMs, activity: "other"))

        recording.save(name: "Herzogstand", load: "")
        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, "Herzogstand")
        XCTAssertEqual(recording.proposedName, "")
    }

    func testSaveTrimsAndFallsBack() throws {
        let (recording, location) = controller()
        _ = try recordWalk(recording, location)
        let proposed = recording.proposedName

        recording.save(name: "  ", load: "")
        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, proposed)

    }

    func testSaveTrimsTheName() throws {
        let (recording, location) = controller()
        _ = try recordWalk(recording, location)
        recording.save(name: "  Alm \n", load: "")
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, "Alm")
    }

    /// The track is gone, so it cannot be renamed: the question and the typed name stay.
    func testAFailedRenameKeepsTheQuestion() throws {
        let (recording, location) = controller()
        let track = try recordWalk(recording, location)
        try sandbox.host.core.deleteTrack(id: track.id)

        recording.save(name: "Herzogstand", load: "")
        XCTAssertNotNil(recording.ended)
        XCTAssertNotNil(recording.message)
        XCTAssertTrue(recording.message?.hasPrefix("Der Name konnte nicht gespeichert werden: ") == true)
    }

    /// Saved after a failed renaming, here with the proposed name: its error goes with the question.
    func testASaveAfterAFailedRenameTakesItsErrorAway() throws {
        let (recording, location) = controller()
        let track = try recordWalk(recording, location)
        try sandbox.host.core.deleteTrack(id: track.id)
        recording.save(name: "Herzogstand", load: "")
        XCTAssertNotNil(recording.message)

        recording.save(name: "", load: "")

        XCTAssertNil(recording.ended)
        XCTAssertNil(recording.message)
    }

    /// A message that is not about the name stays when the track is saved.
    func testASaveLeavesOtherMessages() throws {
        let (recording, location) = controller()
        _ = try recordWalk(recording, location)
        recording.message = "Etwas anderes"

        recording.save(name: "Herzogstand", load: "")

        XCTAssertNil(recording.ended)
        XCTAssertEqual(recording.message, "Etwas anderes")
    }

    /// The record button asks first; the activity started with is chosen next time.
    func testStartAsksAndRemembersTheActivity() {
        let (recording, location) = controller()
        XCTAssertEqual(recording.lastActivity, "other")
        recording.requestStart()
        XCTAssertTrue(recording.choosingActivity)
        XCTAssertFalse(recording.active)
        recording.cancelStart()
        XCTAssertFalse(recording.choosingActivity)

        recording.requestStart()
        recording.start(activity: "mtb")
        XCTAssertFalse(recording.choosingActivity)
        XCTAssertEqual(recording.activity, "mtb")
        XCTAssertEqual(location.activity, "mtb")
        recording.stop()
        let (again, _) = controller()
        XCTAssertEqual(again.lastActivity, "mtb")
    }

    /// A switch makes a section of its own; the GPS follows the activity.
    func testSwitchActivity() throws {
        let (recording, location) = controller()
        recording.start(activity: "bike")
        manager.deliver(FakeLocationManager.walk(count: 30, step: 0.00001))
        location.drain()
        recording.switchActivity("hike")
        XCTAssertEqual(recording.activity, "hike")
        XCTAssertEqual(location.activity, "hike")
        // Later than the first walk, which ends now.
        let on = FakeLocationManager.walk(count: 30, step: 0.00001, from: .init(latitude: 47.5751, longitude: 11.55))
            .map { fix in
                CLLocation(
                    coordinate: fix.coordinate, altitude: fix.altitude, horizontalAccuracy: 5, verticalAccuracy: 5,
                    course: 0, speed: fix.speed, timestamp: fix.timestamp.addingTimeInterval(31))
            }
        manager.deliver(on)
        location.drain()
        XCTAssertEqual(recording.sectionCount, 2)
        recording.stop()
        let track = try XCTUnwrap(recording.ended)
        let detail = try sandbox.host.core.trackDetail(id: track.id)
        XCTAssertEqual(detail.sections.map(\.activity), ["bike", "hike"])
    }

    /// `count` fixes `seconds` apart at one spot, ending `before` seconds ago.
    private static func standing(count: Int, seconds: TimeInterval = 10, before: TimeInterval = 0) -> [CLLocation] {
        let spot = CLLocationCoordinate2D(latitude: 47.575, longitude: 11.55)
        let end = Date().addingTimeInterval(-before)
        return (0..<count).map { index in
            CLLocation(
                coordinate: spot, altitude: 800, horizontalAccuracy: 5, verticalAccuracy: 5, course: -1, speed: 0,
                timestamp: end.addingTimeInterval(Double(index - count + 1) * seconds))
        }
    }

    /// During a rest the GPS is throttled after the chosen level, and no longer after it.
    func testThrottleFollowsRestingAndLevel() async throws {
        let (recording, location) = controller()
        XCTAssertEqual(recording.throttle, .strong)
        recording.start(activity: "hike")
        // Six minutes at one spot, ending a minute ago.
        manager.deliver(Self.standing(count: 37, before: 60))
        location.drain()
        // The core tells the rest at once, through the listener on the main queue.
        try await Task.sleep(nanoseconds: 300_000_000)
        XCTAssertTrue(recording.info.resting)
        XCTAssertEqual(location.restProfile, .restStrong)
        XCTAssertEqual(manager.desiredAccuracy, kCLLocationAccuracyHundredMeters)

        recording.throttle = .moderate
        XCTAssertEqual(manager.desiredAccuracy, kCLLocationAccuracyNearestTenMeters)
        recording.throttle = .off
        XCTAssertNil(location.restProfile)
        XCTAssertEqual(manager.desiredAccuracy, kCLLocationAccuracyBest)
        XCTAssertEqual(defaults.string(forKey: RecordingController.throttleKey), "off")
        recording.throttle = .strong

        // On the way again: two fixes well away from the spot end the rest.
        manager.deliver(FakeLocationManager.walk(count: 20, step: 0.0001, from: .init(latitude: 47.576, longitude: 11.55)))
        location.drain()
        try await Task.sleep(nanoseconds: 300_000_000)
        XCTAssertFalse(recording.info.resting)
        XCTAssertNil(location.restProfile)
        XCTAssertEqual(manager.desiredAccuracy, kCLLocationAccuracyBest)
        recording.stop()
    }

    /// A rest is marked on the line where it began, and stays marked when the app comes back.
    func testRestIsMarkedOnTheLine() async throws {
        let overlay = TrackOverlay(mapView: .init(frame: .zero))
        let location = LocationService(core: sandbox.host.core, manager: manager)
        let recording = RecordingController(
            core: sandbox.host.core, location: location, changes: sandbox.host.recordingChanges, overlay: overlay,
            defaults: defaults)
        recording.start(activity: "hike")
        manager.deliver(FakeLocationManager.walk(count: 20, step: 0.00001, from: .init(latitude: 47.574, longitude: 11.55))
            .map { fix in
                CLLocation(
                    coordinate: fix.coordinate, altitude: fix.altitude, horizontalAccuracy: 5, verticalAccuracy: 5,
                    course: 0, speed: fix.speed, timestamp: fix.timestamp.addingTimeInterval(-500))
            })
        manager.deliver(Self.standing(count: 37, before: 60))
        location.drain()
        try await Task.sleep(nanoseconds: 300_000_000)
        XCTAssertTrue(recording.info.resting)
        XCTAssertEqual(overlay.recordingRests, [overlay.recording.count - 1])
        XCTAssertGreaterThan(overlay.recording.count, 1)

        // A new controller, as after the app came back: the rest comes from the core.
        let again = TrackOverlay(mapView: .init(frame: .zero))
        _ = RecordingController(
            core: sandbox.host.core, location: location, changes: sandbox.host.recordingChanges, overlay: again,
            defaults: defaults)
        XCTAssertEqual(again.recordingRests, overlay.recordingRests)
        recording.stop()
    }

    /// The settings of the rest reach the core: with 15 min, six minutes are no rest.
    func testRestSettingsReachTheCore() async throws {
        let (recording, location) = controller()
        recording.restDwellMin = 15
        XCTAssertEqual(defaults.integer(forKey: RecordingController.restDwellKey), 15)
        recording.start(activity: "hike")
        manager.deliver(Self.standing(count: 37, before: 60))
        location.drain()
        try await Task.sleep(nanoseconds: 300_000_000)
        XCTAssertFalse(recording.info.resting)
        recording.stop()
    }

    // MARK: The extra load

    private var presets: LoadPresets { LoadPresets(defaults: defaults) }

    /// A bike tour asks for the extra load, starting with the one last given on a bike tour.
    func testAsksForTheLoadOfABikeTour() throws {
        presets.remember(3_500, for: "bike")
        presets.remember(8_000, for: "hike")
        let (recording, location) = controller()
        _ = try recordWalk(recording, location, activity: "bike")
        XCTAssertTrue(recording.asksLoad)
        XCTAssertEqual(recording.proposedLoad, "3,5")
        XCTAssertNil(recording.loadError)
    }

    /// Longboard has no energy model: no question, nothing proposed.
    func testDoesNotAskForALongboardTour() throws {
        presets.remember(3_500, for: "longboard")
        let (recording, location) = controller()
        _ = try recordWalk(recording, location, activity: "longboard")
        XCTAssertFalse(recording.asksLoad)
        XCTAssertEqual(recording.proposedLoad, "")
    }

    /// "Speichern" stores the load on the tour and remembers it for the next bike tour.
    func testSaveStoresTheLoadAndRemembersIt() throws {
        let (recording, location) = controller()
        var changed = 0
        recording.onTracksChanged = { changed += 1 }
        let track = try recordWalk(recording, location, activity: "bike")
        XCTAssertEqual(recording.proposedLoad, "")

        recording.save(name: "Runde", load: " 3,5 ")

        XCTAssertNil(recording.ended)
        XCTAssertNil(recording.loadError)
        XCTAssertFalse(recording.asksLoad)
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 3_500)
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, "Runde")
        XCTAssertEqual(presets.grams(for: "bike"), 3_500)
        XCTAssertNil(presets.grams(for: "hike"))
        XCTAssertEqual(changed, 2)
    }

    /// Back to a first start (the UI tests): no activity keeps its extra load, the other settings go too.
    func testResetSettingsForgetsTheLoads() {
        presets.remember(3_500, for: "bike")
        presets.remember(8_000, for: "hike")
        presets.remember(2_000, for: "ski_tour")
        defaults.set("bike", forKey: RecordingController.lastActivityKey)
        defaults.set("unrelated", forKey: "energy.other")

        RecordingController.resetSettings(defaults)

        XCTAssertNil(presets.grams(for: "bike"))
        XCTAssertNil(presets.grams(for: "hike"))
        XCTAssertNil(presets.grams(for: "ski_tour"))
        XCTAssertNil(defaults.object(forKey: "energy.load.bike"))
        XCTAssertNil(defaults.object(forKey: RecordingController.lastActivityKey))
        XCTAssertEqual(defaults.string(forKey: "energy.other"), "unrelated", "only the loads go")
    }

    /// An empty field stores no load and forgets the preset of the activity.
    func testAnEmptyLoadStoresNothingAndClearsThePreset() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = controller()
        let track = try recordWalk(recording, location, activity: "bike")
        XCTAssertEqual(recording.proposedLoad, "3,5")

        recording.save(name: recording.proposedName, load: "")

        XCTAssertNil(recording.ended)
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
        XCTAssertNil(presets.grams(for: "bike"))
    }

    /// The core refuses the load (above 100 kg): the name is saved, the question stays with
    /// the range below the field, and the preset is not touched.
    func testAFailingLoadKeepsTheQuestion() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = controller()
        let track = try recordWalk(recording, location, activity: "bike")

        recording.save(name: "Runde", load: "101")

        XCTAssertNotNil(recording.ended)
        XCTAssertTrue(recording.asksLoad)
        XCTAssertEqual(recording.loadError, "Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.")
        XCTAssertEqual(recording.proposedLoad, "3,5")
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, "Runde")
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
        XCTAssertEqual(presets.grams(for: "bike"), 3_500)

        // Corrected, it goes through; the error goes with the question.
        recording.save(name: "Runde", load: "10")
        XCTAssertNil(recording.ended)
        XCTAssertNil(recording.loadError)
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 10_000)
        XCTAssertEqual(presets.grams(for: "bike"), 10_000)
    }

    /// The name was stored before the load failed; the field emptied, the next save goes back to the
    /// proposed name.
    func testABlankNameAfterAFailedLoadGoesBackToTheProposedOne() throws {
        let (recording, location) = controller()
        _ = try recordWalk(recording, location, activity: "bike")
        let proposed = recording.proposedName
        recording.save(name: "Runde", load: "101")
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, "Runde")

        recording.save(name: "  ", load: "3")

        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, proposed)
    }

    /// A new start drops the question about the extra load with the ended track.
    func testANewStartDropsTheLoadQuestion() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = controller()
        _ = try recordWalk(recording, location, activity: "bike")
        recording.save(name: "Runde", load: "abc")
        XCTAssertNotNil(recording.loadError)

        recording.requestStart()

        XCTAssertNil(recording.ended)
        XCTAssertFalse(recording.asksLoad)
        XCTAssertEqual(recording.proposedLoad, "")
        XCTAssertNil(recording.loadError)
        recording.cancelStart()
    }

    /// A load that is no number: a hint below the field, nothing is saved, not even the name.
    func testAnInvalidLoadStoresNothing() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = controller()
        let track = try recordWalk(recording, location, activity: "bike")
        let proposed = recording.proposedName

        recording.save(name: "Runde", load: "abc")

        XCTAssertNotNil(recording.ended)
        XCTAssertEqual(recording.loadError, "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.")
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, proposed)
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
        XCTAssertEqual(presets.grams(for: "bike"), 3_500)
    }

    final class Counter { var value = 0 }

    /// A controller whose loaded route has a packing list of `packG` grams; `reads` counts the reads.
    private func packController(
        packG: UInt64 = 26_300, missing: [String] = [], reads: Counter? = nil
    ) -> (RecordingController, LocationService) {
        let host = sandbox.host
        let location = LocationService(core: host.core, manager: manager)
        let weight = PackWeight(totalG: packG + 1_200, packG: packG, missing: missing, gearCount: 5)
        let recording = RecordingController(
            core: host.core, location: location, changes: host.recordingChanges, defaults: defaults,
            packLoad: {
                reads?.value += 1
                return PackLoad(routeName: "Herzogstand", weight: weight)
            })
        return (recording, location)
    }

    /// The loaded route has a packing list: the question shows it; the field keeps its preset.
    func testOffersThePackListOfTheLoadedRoute() throws {
        presets.remember(14_800, for: "bike")
        let (recording, location) = packController()
        _ = try recordWalk(recording, location, activity: "bike")
        XCTAssertEqual(recording.packLoad?.routeName, "Herzogstand")
        XCTAssertEqual(recording.packLoad?.weight.packG, 26_300)
        XCTAssertEqual(recording.proposedLoad, "14,8")
    }

    /// No question about a load (Longboard): the list is not even read.
    func testNoPackListWhenNotAskedForALoad() throws {
        let reads = Counter()
        let (recording, location) = packController(reads: reads)
        _ = try recordWalk(recording, location, activity: "longboard")
        XCTAssertNil(recording.packLoad)
        XCTAssertEqual(reads.value, 0)
    }

    /// The tour carries the list and the typed part; only the typed part is the next preset.
    func testSaveStoresTheSumAndRemembersOnlyTheTypedPart() throws {
        let (recording, location) = packController()
        let track = try recordWalk(recording, location, activity: "bike")

        recording.save(name: "", load: "14,8")

        XCTAssertNil(recording.ended)
        XCTAssertNil(recording.loadError)
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 41_100)
        XCTAssertEqual(presets.grams(for: "bike"), 14_800)
    }

    /// The list taken out: only the typed part counts.
    func testWithoutThePackListOnlyTheTypedPartCounts() throws {
        let (recording, location) = packController()
        let track = try recordWalk(recording, location, activity: "bike")

        recording.save(name: "", load: "14,8", countPack: false)

        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 14_800)
        XCTAssertEqual(presets.grams(for: "bike"), 14_800)
    }

    /// An empty field: the list alone is stored, and the preset goes.
    func testAnEmptyFieldStoresTheListAndClearsThePreset() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = packController()
        let track = try recordWalk(recording, location, activity: "bike")

        recording.save(name: "", load: "")

        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 26_300)
        XCTAssertNil(presets.grams(for: "bike"))
    }

    /// Above 100 kg together: the hint, nothing stored, not even the name; without the list it goes through.
    func testASumOverTheLimitStoresNothing() throws {
        presets.remember(3_500, for: "bike")
        let (recording, location) = packController()
        let track = try recordWalk(recording, location, activity: "bike")
        let proposed = recording.proposedName

        recording.save(name: "Runde", load: "80")

        XCTAssertNotNil(recording.ended)
        XCTAssertEqual(recording.loadError, "Zusammen höchstens 100 kg.")
        XCTAssertEqual(try sandbox.host.core.listTracks().first?.name, proposed)
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
        XCTAssertEqual(presets.grams(for: "bike"), 3_500)

        recording.save(name: "Runde", load: "80", countPack: false)

        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG, 80_000)
    }

    /// A list that weighs nothing and an empty field: no extra load, never 0.
    func testAZeroSumStoresNoLoad() throws {
        let (recording, location) = packController(packG: 0, missing: ["Zelt"])
        let track = try recordWalk(recording, location, activity: "bike")
        XCTAssertNotNil(recording.packLoad)

        recording.save(name: "", load: "")

        XCTAssertNil(recording.ended)
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
    }

    /// A field that is no number with a list: the known hint, nothing stored.
    func testAnInvalidFieldWithAListStoresNothing() throws {
        let (recording, location) = packController()
        let track = try recordWalk(recording, location, activity: "bike")

        recording.save(name: "", load: "abc")

        XCTAssertNotNil(recording.ended)
        XCTAssertEqual(recording.loadError, "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.")
        XCTAssertNil(try sandbox.host.core.trackDetail(id: track.id).energy.extraLoadG)
    }

    func testSavingClearsThePackList() throws {
        let (recording, location) = packController()
        _ = try recordWalk(recording, location, activity: "bike")
        XCTAssertNotNil(recording.packLoad)

        recording.save(name: "", load: "")

        XCTAssertNil(recording.packLoad)
    }

    /// "Verwerfen" remembers nothing.
    func testDiscardRemembersNothing() throws {
        presets.remember(3_500, for: "hike")
        let (recording, location) = controller()
        _ = try recordWalk(recording, location, activity: "hike")
        XCTAssertTrue(recording.asksLoad)

        recording.discard()

        XCTAssertNil(recording.ended)
        XCTAssertFalse(recording.asksLoad)
        XCTAssertEqual(presets.grams(for: "hike"), 3_500)
        XCTAssertNil(presets.grams(for: "bike"))
    }

    func testDiscardDeletesTheTrack() throws {
        let (recording, location) = controller()
        _ = try recordWalk(recording, location)
        recording.discard()
        XCTAssertNil(recording.ended)
        XCTAssertEqual(try sandbox.host.core.listTracks().count, 0)
    }

    /// Without a point there is nothing to ask about.
    func testEmptyRecordingIsGone() {
        let (recording, _) = controller()
        recording.start(activity: "other")
        recording.stop()
        XCTAssertNil(recording.ended)
        XCTAssertEqual(recording.notice, "Es wurde kein Punkt aufgezeichnet.")
    }

    /// More than two minutes without a fix is told once a fix comes again.
    func testGapIsTold() {
        let (recording, location) = controller()
        recording.start(activity: "other")
        let start = CLLocationCoordinate2D(latitude: 47.6, longitude: 11.5)
        manager.deliver([CLLocation(coordinate: start, altitude: 700, horizontalAccuracy: 5, verticalAccuracy: 5,
                                    timestamp: Date())])
        XCTAssertNil(recording.notice)
        manager.deliver([CLLocation(coordinate: start, altitude: 700, horizontalAccuracy: 5, verticalAccuracy: 5,
                                    timestamp: Date().addingTimeInterval(300))])
        location.drain()
        XCTAssertEqual(recording.notice, "GPS war 5 min weg. Die Aufzeichnung läuft weiter.")
        recording.stop()
    }

    /// The notice of a gap goes by itself: the GPS is back.
    func testGapNoticeGoes() async throws {
        let seconds = RecordingController.gapNoticeSeconds
        RecordingController.gapNoticeSeconds = 0.2
        defer { RecordingController.gapNoticeSeconds = seconds }
        let (recording, location) = controller()
        recording.start(activity: "other")
        let start = CLLocationCoordinate2D(latitude: 47.6, longitude: 11.5)
        manager.deliver([CLLocation(coordinate: start, altitude: 700, horizontalAccuracy: 5, verticalAccuracy: 5,
                                    timestamp: Date())])
        manager.deliver([CLLocation(coordinate: start, altitude: 700, horizontalAccuracy: 5, verticalAccuracy: 5,
                                    timestamp: Date().addingTimeInterval(300))])
        location.drain()
        XCTAssertNotNil(recording.notice)
        try await Task.sleep(nanoseconds: 500_000_000)
        XCTAssertNil(recording.notice)
        recording.stop()
    }

    /// The listener's points reach the line, each once.
    func testAppendedPointsReachTheLine() async throws {
        let overlay = TrackOverlay(mapView: .init(frame: .zero))
        let location = LocationService(core: sandbox.host.core, manager: manager)
        let recording = RecordingController(
            core: sandbox.host.core, location: location, changes: sandbox.host.recordingChanges, overlay: overlay,
            defaults: defaults)
        recording.start(activity: "other")
        manager.deliver(FakeLocationManager.walk(count: 10))
        location.drain()
        // The core tells about new points at most four times a second; a pause tells at once.
        recording.pause()
        // The listener hands over on the main queue.
        try await Task.sleep(nanoseconds: 200_000_000)
        let core = sandbox.host.core.recordingLine().flatMap { $0 }.count
        XCTAssertGreaterThan(core, 1)
        XCTAssertEqual(overlay.recording.flatMap { $0 }.count, core)
        recording.resume()
        manager.deliver(FakeLocationManager.walk(count: 5, from: .init(latitude: 47.58, longitude: 11.55)))
        location.drain()
        // The last points come with the end; the line goes away all the same.
        recording.stop()
        try await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertTrue(overlay.recording.isEmpty)
    }

    /// A recording left running by an app that was ended.
    private func interruptedHost() throws -> CoreHost {
        let core = sandbox.host.core
        _ = try core.startRecording(activity: "hike")
        for location in FakeLocationManager.walk(count: 60, step: 0.00001) {
            core.handleFix(fix: LocationService.fix(location))
        }
        return try CoreHost(
            dataDirectory: sandbox.root.appendingPathComponent("data", isDirectory: true),
            documentsDirectory: sandbox.root.appendingPathComponent("Documents", isDirectory: true))
    }

    /// A recording the app was ended during is saved at the next start and told.
    func testInterruptedIsSaved() throws {
        let host = try interruptedHost()
        let (recording, _) = controller(host: host)
        XCTAssertFalse(recording.active)
        XCTAssertFalse(manager.updating)
        XCTAssertEqual(recording.notice, RecordingController.interruptedNotice)
        let tracks = try host.core.listTracks()
        XCTAssertEqual(tracks.count, 1)
        XCTAssertEqual(tracks[0].name, RecordingController.name(startedMs: tracks[0].startedMs, activity: "hike"))
        XCTAssertNil(try host.core.interruptedRecording())
    }
}
