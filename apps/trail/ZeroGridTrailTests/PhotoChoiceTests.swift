import XCTest
@testable import ZeroGridTrail

/// "Auswählen" in an open tour: photos chosen and deleted together, after a question.
@MainActor
final class PhotoChoiceTests: XCTestCase {
    private var sandbox: Sandbox!
    private let suite = "PhotoChoiceTests"

    override func setUp() async throws {
        sandbox = try Sandbox()
    }

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
        sandbox.remove()
    }

    private struct Refused: Error {}

    /// The recorded tour with `count` photos in its first section; their ids in the order put in.
    private func tourWithPhotos(_ count: Int) throws -> (TracksController, [String]) {
        let recorded = try RecordedTrack(sandbox, suite: suite)
        let files = try (0..<count).map { index -> URL in
            let url = LibraryImport.scratchFolder().appendingPathComponent("p\(index).jpg")
            try MediaFakes.jpeg().write(to: url)
            return url
        }
        recorded.tracks.insertImages(track: recorded.track.id, section: 0, files: files)
        XCTAssertNil(recorded.tracks.message)
        let ids = recorded.tracks.media(for: 0).filter { $0.kind == "photo" }.map(\.id)
        XCTAssertEqual(ids.count, count)
        return (recorded.tracks, ids)
    }

    private func photoIds(_ tracks: TracksController) -> Set<String> {
        Set(tracks.media(for: 0).filter { $0.kind == "photo" }.map(\.id))
    }

    func testChooseAndDelete() throws {
        let (tracks, ids) = try tourWithPhotos(3)
        var changes = 0
        tracks.onChanged = { changes += 1 }
        tracks.startChoosing()
        XCTAssertTrue(tracks.choosingPhotos)
        tracks.toggle(photo: ids[0])
        tracks.toggle(photo: ids[1])
        tracks.toggle(photo: ids[2])
        tracks.toggle(photo: ids[2])
        XCTAssertEqual(tracks.chosenPhotos, [ids[0], ids[1]])

        tracks.deleteChosen()
        XCTAssertEqual(photoIds(tracks), [ids[2]])
        XCTAssertFalse(tracks.choosingPhotos)
        XCTAssertTrue(tracks.chosenPhotos.isEmpty)
        XCTAssertEqual(changes, 1, "the tour is read once, not once per photo")
        XCTAssertNil(tracks.message)
    }

    /// A chosen photo deleted meanwhile (on another device) is neither counted nor deleted again.
    func testAPhotoGoneMeanwhileIsNotCounted() throws {
        let (tracks, ids) = try tourWithPhotos(2)
        let track = try XCTUnwrap(tracks.selected?.summary.id)
        tracks.startChoosing()
        tracks.toggle(photo: ids[0])
        tracks.toggle(photo: ids[1])
        try sandbox.host.core.deleteMedia(id: ids[0])
        tracks.mediaChanged(track: track)
        XCTAssertEqual(tracks.chosenPhotos, [ids[1]])

        var asked: [String] = []
        let core = sandbox.host.core
        tracks.deleteMedia = { id in
            asked.append(id)
            try core.deleteMedia(id: id)
        }
        tracks.deleteChosen()
        XCTAssertEqual(asked, [ids[1]])
        XCTAssertTrue(photoIds(tracks).isEmpty)
        XCTAssertNil(tracks.message)
    }

    /// One that cannot be deleted stays; the others are gone, and the notice counts it.
    func testSomeCannotBeDeleted() throws {
        let (tracks, ids) = try tourWithPhotos(2)
        let core = sandbox.host.core
        tracks.deleteMedia = { id in
            if id == ids[0] { throw Refused() }
            try core.deleteMedia(id: id)
        }
        tracks.startChoosing()
        tracks.toggle(photo: ids[0])
        tracks.toggle(photo: ids[1])
        tracks.deleteChosen()
        XCTAssertEqual(photoIds(tracks), [ids[0]])
        XCTAssertEqual(tracks.message, "1 Foto konnte nicht gelöscht werden.")
        XCTAssertFalse(tracks.choosingPhotos)
    }

    /// Closing the tour ends the choice; nothing is deleted.
    func testClosingEndsTheChoice() throws {
        let (tracks, ids) = try tourWithPhotos(1)
        let track = try XCTUnwrap(tracks.selected?.summary)
        tracks.startChoosing()
        tracks.toggle(photo: ids[0])
        tracks.close()
        XCTAssertFalse(tracks.choosingPhotos)
        XCTAssertTrue(tracks.chosenPhotos.isEmpty)
        tracks.open(track)
        XCTAssertEqual(photoIds(tracks), [ids[0]])
        XCTAssertTrue(tracks.chosenPhotos.isEmpty)
        // "Fertig" ends it too.
        tracks.startChoosing()
        tracks.toggle(photo: ids[0])
        tracks.endChoosing()
        XCTAssertFalse(tracks.choosingPhotos)
        XCTAssertTrue(tracks.chosenPhotos.isEmpty)
    }

    /// Only photos of the open tour can be chosen, and only while choosing.
    func testOnlyPhotosOfTheTourAreChosen() throws {
        let (tracks, ids) = try tourWithPhotos(1)
        tracks.toggle(photo: ids[0])
        XCTAssertTrue(tracks.chosenPhotos.isEmpty, "not choosing")
        tracks.startChoosing()
        tracks.toggle(photo: "not-a-photo-of-this-tour")
        XCTAssertTrue(tracks.chosenPhotos.isEmpty)
    }

    func testQuestionTexts() {
        let library = "Bilder in deiner Mediathek werden nicht gelöscht."
        let one = PhotoTexts.question(count: 1, account: false)
        XCTAssertEqual(one.title, "Foto löschen?")
        XCTAssertEqual(one.message, library)
        let oneSynced = PhotoTexts.question(count: 1, account: true)
        XCTAssertEqual(oneSynced.title, "Foto löschen?")
        XCTAssertEqual(oneSynced.message, "Mit Konto wird es auf allen Geräten gelöscht. \(library)")
        let three = PhotoTexts.question(count: 3, account: false)
        XCTAssertEqual(three.title, "3 Fotos löschen?")
        XCTAssertEqual(three.message, library)
        let threeSynced = PhotoTexts.question(count: 3, account: true)
        XCTAssertEqual(threeSynced.title, "3 Fotos löschen?")
        XCTAssertEqual(threeSynced.message, "Mit Konto werden sie auf allen Geräten gelöscht. \(library)")

        XCTAssertEqual(PhotoTexts.failed(1), "1 Foto konnte nicht gelöscht werden.")
        XCTAssertEqual(PhotoTexts.failed(2), "2 Fotos konnten nicht gelöscht werden.")
    }
}
