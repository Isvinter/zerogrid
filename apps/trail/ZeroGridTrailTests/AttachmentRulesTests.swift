import XCTest
@testable import ZeroGridTrail

/// The decisions behind the views of attachments: which buttons a card has, what a
/// picture's box shows, which pictures are sent, what a chosen point is called, what
/// can be chosen, and which page stands over a conversation.
final class AttachmentRulesTests: XCTestCase {
    private func message(_ attachment: AttachmentInfo?, fromMe: Bool = false) -> MessageInfo {
        MessageInfo(
            id: "m", fromMe: fromMe, text: "", attachment: attachment, sentAtMs: 0, state: "sent", reason: "",
            filesWaiting: 0)
    }

    private let point = AttachmentInfo.point(lat: 47.5, lon: 11.5, name: "Hütte", address: nil)

    private func route(_ file: String = "here", taken: String? = nil) -> AttachmentInfo {
        .route(name: "Runde", profile: "hike", distanceM: 4_200, ascentM: nil, file: file, taken: taken)
    }

    private func tour(
        _ file: String = "here", parts: UInt32 = 6, here: UInt32 = 6, missing: UInt32 = 0, canAdd: UInt32 = 0,
        taken: String? = nil
    ) -> AttachmentInfo {
        .tour(
            name: "Risserkogel", activity: "hike", startedMs: nil, distanceM: nil, ascentM: nil, photos: 4, notes: 2,
            parts: parts, partsHere: here, missing: missing, canAdd: canAdd, file: file, taken: taken)
    }

    private func card(
        _ attachment: AttachmentInfo?, fromMe: Bool = false, wished: Bool = false, wifi: Bool = false
    ) throws -> AttachmentCard {
        try XCTUnwrap(AttachmentCard(message(attachment, fromMe: fromMe), wished: wished, waitsForWifi: wifi))
    }

    private func titles(_ card: AttachmentCard) -> [String] { card.buttons.map(\.title) }
    private func actions(_ card: AttachmentCard) -> [AttachmentCard.Action] { card.buttons.map(\.action) }
    private func states(_ card: AttachmentCard) -> [String] { card.states.map(\.text) }

    // MARK: - Cards

    func testTextAndPicturesHaveNoCard() {
        XCTAssertNil(AttachmentCard(message(nil), wished: false, waitsForWifi: false))
        let picture = message(.image(width: 1, height: 1, file: "here"))
        XCTAssertNil(AttachmentCard(picture, wished: false, waitsForWifi: false))
    }

    func testAPointIsLookedAtAndRoutedTo() throws {
        for fromMe in [false, true] {
            let card = try card(point, fromMe: fromMe)
            XCTAssertEqual(titles(card), ["Auf Karte", "Route hierher"])
            XCTAssertEqual(actions(card), [.look, .routeHere])
            XCTAssertTrue(card.buttons.allSatisfy(\.enabled))
            XCTAssertEqual(states(card), [])
        }
    }

    func testOnlyWhatOthersSentIsTakenOver() throws {
        XCTAssertEqual(titles(try card(route())), ["Ansehen", "Übernehmen"])
        XCTAssertEqual(titles(try card(tour())), ["Ansehen", "Übernehmen"])
        XCTAssertEqual(titles(try card(route(), fromMe: true)), ["Ansehen"])
        XCTAssertEqual(titles(try card(tour(), fromMe: true)), ["Ansehen"])
    }

    func testAnUnknownAttachmentSaysSo() throws {
        let card = try card(.unknown)
        XCTAssertEqual(card.title, "Anhang")
        XCTAssertEqual(card.facts, "Diese Version von Trail kann ihn nicht zeigen.")
        XCTAssertEqual(titles(card), [])
    }

    /// A line in the conversation says it, without a button.
    func testALivePositionHasNoCard() {
        for begins in [true, false] {
            let live = message(.live(begins: begins, untilMs: nil, running: begins))
            XCTAssertNil(AttachmentCard(live, wished: false, waitsForWifi: false))
            XCTAssertNil(AttachmentCard.mapButton(live))
        }
    }

    /// What can be fetched or is on its way can be asked for; what is not at the server cannot.
    func testButtonsAreLockedWhereNothingCanCome() throws {
        for file in ["here", "loading", "not_fetched", "failed"] {
            XCTAssertTrue(try card(route(file)).buttons.allSatisfy(\.enabled), file)
        }
        let waiting = try card(tour("waiting", here: 0))
        XCTAssertFalse(waiting.buttons.contains(where: \.enabled))
        XCTAssertEqual(states(waiting), ["Noch nicht angekommen"])
        XCTAssertEqual(waiting.states.first?.mark, .clock)
        // One's own that failed is gone: there is nothing to fetch.
        XCTAssertFalse(try card(route("failed"), fromMe: true).buttons.contains(where: \.enabled))
        XCTAssertTrue(try card(route("not_fetched"), fromMe: true).buttons.allSatisfy(\.enabled))
    }

    func testStateOfTheFile() throws {
        XCTAssertEqual(states(try card(route("not_fetched"))), [])
        let loading = try card(route("loading"))
        XCTAssertEqual(states(loading), ["Wird geladen …"])
        XCTAssertEqual(loading.states.first?.mark, .spinner)
        let failed = try card(route("failed"))
        XCTAssertEqual(states(failed), ["Konnte nicht geladen werden"])
        XCTAssertEqual(failed.states.first?.mark, .alert)
        // Asked for a moment ago, the core does not say so yet.
        XCTAssertEqual(states(try card(route("not_fetched"), wished: true)), ["Wird geladen …"])
        XCTAssertEqual(states(try card(route("failed"), wished: true)), ["Wird geladen …"])
        XCTAssertEqual(states(try card(route(), wished: true)), [])
    }

    func testATourHalfHere() throws {
        let atHome = try card(tour(here: 3))
        XCTAssertEqual(states(atHome), ["3 von 6 Fotos und Notizen sind da"])
        XCTAssertEqual(titles(atHome), ["Ansehen", "Übernehmen"])
        let mobile = try card(tour(here: 3), wifi: true)
        XCTAssertEqual(states(mobile), ["3 von 6 Fotos und Notizen sind da – der Rest kommt im WLAN"])
        XCTAssertEqual(titles(mobile), ["Ansehen", "Übernehmen", "Jetzt laden"])
        XCTAssertEqual(actions(mobile).last, .load)
        // All here, or one's own: nothing to load.
        XCTAssertEqual(titles(try card(tour(), wifi: true)), ["Ansehen", "Übernehmen"])
        XCTAssertEqual(states(try card(tour(here: 3), fromMe: true, wifi: true)), [])
        XCTAssertEqual(titles(try card(tour(here: 3), fromMe: true, wifi: true)), ["Ansehen"])
    }

    func testTakenOver() throws {
        let route = try card(route(taken: "r"))
        XCTAssertEqual(states(route), ["Übernommen"])
        XCTAssertEqual(route.states.first?.mark, .check)
        XCTAssertEqual(titles(route), ["Öffnen"])
        // Missing, but nothing that could be added now.
        let lacking = try card(tour(missing: 3, taken: "t"))
        XCTAssertEqual(states(lacking), ["Übernommen – 3 Fotos oder Notizen fehlen noch"])
        XCTAssertEqual(titles(lacking), ["Öffnen"])
        let more = try card(tour(missing: 3, canAdd: 2, taken: "t"))
        XCTAssertEqual(titles(more), ["Öffnen", "Ergänzen"])
        XCTAssertEqual(actions(more), [.reveal, .take])
        let mobile = try card(tour(here: 3, missing: 3, taken: "t"), wifi: true)
        XCTAssertEqual(titles(mobile), ["Öffnen", "Jetzt laden"])
        XCTAssertEqual(states(mobile).count, 2)
    }

    func testButtonsStandInRowsOfTwo() throws {
        let card = try card(tour(here: 3), wifi: true)
        XCTAssertEqual(card.rows.map { $0.map(\.title) }, [["Ansehen", "Übernehmen"], ["Jetzt laden"]])
        XCTAssertEqual(try self.card(.unknown).rows.count, 0)
    }

    func testIdentifiersOfTheButtons() throws {
        let all: [(AttachmentCard.Action, String)] = [
            (.look, "message-look-2"), (.routeHere, "message-route-here-2"), (.take, "message-take-2"),
            (.reveal, "message-reveal-2"), (.load, "message-load-2"),
        ]
        for (action, identifier) in all { XCTAssertEqual(action.identifier(2), identifier) }
    }

    /// Below the map: what one can do with what is looked at.
    func testTheButtonBelowTheMap() {
        XCTAssertEqual(AttachmentCard.mapButton(message(point))?.title, "Route hierher")
        XCTAssertEqual(AttachmentCard.mapButton(message(point, fromMe: true))?.action, .routeHere)
        XCTAssertEqual(AttachmentCard.mapButton(message(route()))?.title, "Übernehmen")
        XCTAssertEqual(AttachmentCard.mapButton(message(route(taken: "r")))?.title, "Öffnen")
        XCTAssertEqual(AttachmentCard.mapButton(message(tour()))?.action, .take)
        XCTAssertEqual(AttachmentCard.mapButton(message(tour(canAdd: 2, taken: "t")))?.action, .reveal)
        XCTAssertNil(AttachmentCard.mapButton(message(route(), fromMe: true)))
        XCTAssertNil(AttachmentCard.mapButton(message(.unknown)))
    }

    func testWhereAButtonLeads() {
        XCTAssertEqual(MessagesExit(.reveal, of: message(tour(taken: "t"))), .tour("t"))
        XCTAssertEqual(MessagesExit(.reveal, of: message(route(taken: "r"))), .route("r"))
        XCTAssertNil(MessagesExit(.reveal, of: message(route())))
        XCTAssertEqual(MessagesExit(.routeHere, of: message(point)), .place(LatLon(lat: 47.5, lon: 11.5)))
        XCTAssertNil(MessagesExit(.look, of: message(point)))
        XCTAssertNil(MessagesExit(.take, of: message(route(taken: "r"))))
    }

    // MARK: - Pictures

    func testAPictureBoxOffersLoading() {
        func box(_ file: String, fromMe: Bool = false, unreadable: Bool = false) -> PictureBox {
            PictureBox(width: 1200, height: 900, file: file, fromMe: fromMe, unreadable: unreadable)
        }
        XCTAssertTrue(box("here").shows)
        XCTAssertFalse(box("here").offers)
        XCTAssertEqual(box("not_fetched").words, "Nicht auf diesem iPhone")
        XCTAssertTrue(box("not_fetched").offers)
        XCTAssertTrue(box("not_fetched", fromMe: true).offers)
        XCTAssertTrue(box("failed").offers)
        XCTAssertFalse(box("failed", fromMe: true).offers)
        XCTAssertFalse(box("loading").offers)
        XCTAssertFalse(box("waiting").offers)
        XCTAssertEqual(box("waiting").mark, .clock)
        XCTAssertEqual(box("loading").mark, .spinner)
        XCTAssertEqual(box("failed").mark, .alert)
        XCTAssertNil(box("not_fetched").mark)
        // Here, but not to be read: fetching it again would bring the same file.
        for fromMe in [false, true] {
            let broken = box("here", fromMe: fromMe, unreadable: true)
            XCTAssertFalse(broken.shows)
            XCTAssertFalse(broken.offers)
            XCTAssertEqual(broken.words, "Bild konnte nicht geladen werden")
            XCTAssertEqual(broken.mark, .alert)
        }
    }

    /// Too small for the words and a button of 44 points: only the sign, and all of it is the button.
    func testASmallPictureBoxShowsOnlyItsSign() {
        func box(_ width: UInt32, _ height: UInt32, _ file: String = "failed") -> PictureBox {
            PictureBox(width: width, height: height, file: file, fromMe: false, unreadable: false)
        }
        XCTAssertFalse(box(1200, 900).signOnly)
        XCTAssertFalse(box(900, 1200).signOnly)
        XCTAssertTrue(box(4000, 500).signOnly, "too low")
        XCTAssertTrue(box(500, 4000).signOnly, "too narrow")
        // Without a button the words need less room.
        XCTAssertFalse(box(1200, 450, "loading").signOnly)
        XCTAssertTrue(box(1200, 450).signOnly)
        for size in [box(8000, 100).size, box(100, 8000).size] {
            XCTAssertGreaterThanOrEqual(size.height, 44)
            XCTAssertGreaterThanOrEqual(size.width, 44)
        }
        XCTAssertEqual(box(1200, 900).size, MessageTexts.imageBox(width: 1200, height: 900))
    }

    private func files(_ count: Int) -> [URL] {
        (0..<count).map { URL(fileURLWithPath: "/tmp/\($0).jpg") }
    }

    func testAtMostTenPictures() {
        let ten = PictureBatch(files(10))
        XCTAssertEqual(ten.pictures.count, 10)
        XCTAssertNil(ten.notice)
        XCTAssertEqual(ten.surplus, [])
        let eleven = PictureBatch(files(12))
        XCTAssertEqual(eleven.pictures, Array(files(12).prefix(10)))
        XCTAssertEqual(eleven.surplus, Array(files(12).suffix(2)))
        XCTAssertEqual(eleven.notice, "Höchstens 10 auf einmal: hier sind die ersten 10.")
    }

    func testPicturesAreTakenOutAndSent() {
        var batch = PictureBatch(files(12))
        batch.remove(files(12)[1])
        XCTAssertEqual(batch.pictures.count, 9)
        XCTAssertFalse(batch.pictures.contains(files(12)[1]))
        XCTAssertNil(batch.notice, "these are no longer the first ten")

        var sent = PictureBatch(files(3))
        XCTAssertEqual(sent.attachments, files(3).map { .picture($0) })
        XCTAssertEqual(sent.keep([.picture(files(3)[1]), .picture(files(3)[2])]), [files(3)[0]])
        XCTAssertEqual(sent.pictures, Array(files(3).suffix(2)))
        XCTAssertEqual(sent.keep([]), Array(files(3).suffix(2)))
        XCTAssertTrue(sent.pictures.isEmpty)
    }

    /// A picture that changed under the same name is another one.
    func testTheKeyOfAPictureFollowsItsFile() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: url) }
        XCTAssertNil(PictureKey.of(url), "no file, no picture")
        try Data([1, 2]).write(to: url)
        let first = try XCTUnwrap(PictureKey.of(url))
        XCTAssertEqual(PictureKey.of(url), first)
        try Data([1, 2, 3]).write(to: url)
        XCTAssertNotEqual(PictureKey.of(url), first)
        let other = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: other) }
        try FileManager.default.copyItem(at: url, to: other)
        XCTAssertNotEqual(PictureKey.of(other), PictureKey.of(url), "the folder names the account")
    }

    // MARK: - The name of a point

    func testAPointFromTheMap() {
        var choice = PointChoice(.map)
        XCTAssertFalse(choice.searching)
        XCTAssertFalse(choice.unknown)
        XCTAssertEqual(choice.title, "Punkt von der Karte")
        XCTAssertEqual(choice.name, "Kartenpunkt")
        XCTAssertFalse(choice.located(ageS: 1), "the map stays where it is")
        choice.pin(metresFromOwn: 0)
        XCTAssertEqual(choice.name, "Kartenpunkt")
    }

    func testTheOwnPositionGivesTheName() {
        var choice = PointChoice(.here)
        XCTAssertEqual(choice.title, "Mein Standort")
        XCTAssertTrue(choice.searching)
        XCTAssertEqual(choice.name, "Kartenpunkt", "sent while waiting it is only a point")
        XCTAssertTrue(choice.located(ageS: 60))
        XCTAssertFalse(choice.searching)
        XCTAssertEqual(choice.name, "Mein Standort")
        XCTAssertFalse(choice.located(ageS: 1), "the map goes there once")
        // A zoom or a slip of the finger is no move; a way off it is, and back again.
        choice.pin(metresFromOwn: 9)
        XCTAssertEqual(choice.name, "Mein Standort")
        choice.drag()
        choice.pin(metresFromOwn: 40)
        XCTAssertEqual(choice.name, "Kartenpunkt")
        choice.pin(metresFromOwn: 1)
        XCTAssertEqual(choice.name, "Mein Standort")
    }

    func testAnOldPositionDoesNotCount() {
        var choice = PointChoice(.here)
        XCTAssertFalse(choice.located(ageS: 61))
        XCTAssertTrue(choice.searching)
        choice.gaveUp()
        XCTAssertFalse(choice.searching)
        XCTAssertTrue(choice.unknown)
        XCTAssertEqual(choice.name, "Kartenpunkt")
        // One that comes after all is taken while the map was not touched.
        XCTAssertTrue(choice.located(ageS: 0))
        XCTAssertFalse(choice.unknown)
        XCTAssertEqual(choice.name, "Mein Standort")
        choice.gaveUp()
        XCTAssertFalse(choice.unknown, "found meanwhile")
    }

    func testALatePositionDoesNotPullTheMapAway() {
        var choice = PointChoice(.here)
        choice.drag()
        XCTAssertFalse(choice.located(ageS: 1))
        XCTAssertFalse(choice.searching, "it is known now")
        XCTAssertFalse(choice.unknown)
        XCTAssertEqual(choice.name, "Kartenpunkt")
        choice.pin(metresFromOwn: 500)
        XCTAssertEqual(choice.name, "Kartenpunkt")
    }

    func testATypedNameStays() {
        var choice = PointChoice(.here)
        // The field hands over what it shows when it gets the focus.
        choice.type("Kartenpunkt")
        XCTAssertTrue(choice.located(ageS: 1))
        XCTAssertEqual(choice.name, "Mein Standort")
        choice.type("Treffpunkt")
        choice.pin(metresFromOwn: 900)
        XCTAssertEqual(choice.name, "Treffpunkt")
        XCTAssertEqual(choice.sentName, "Treffpunkt")
        choice.type("")
        XCTAssertEqual(choice.name, "", "an emptied field stays empty while typing")
        XCTAssertEqual(choice.sentName, "Kartenpunkt")
        choice.type("  Bank \n")
        XCTAssertEqual(choice.sentName, "Bank")
        // The core takes 200 characters.
        choice.type(String(repeating: "ä", count: 250))
        XCTAssertEqual(choice.sentName.unicodeScalars.count, 200)
    }

    // MARK: - Choosing

    private let berlin: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }()

    func testWhatCanBeChosen() {
        let track = TrackSummary(
            id: "t", name: nil, activity: "mtb", startedMs: 1_796_468_400_000, distanceM: 18_300, movingS: 0,
            ascentM: nil, sync: "", takenFrom: nil, counts: true)
        XCTAssertEqual(
            MessageChoice(track, calendar: berlin),
            MessageChoice(id: "t", title: "Tour", facts: "05.12.2026 · MTB · 18,3 km"))
        let route = SavedRoute(
            id: "r", name: "Runde", profile: "hike+mtb", distanceM: 14_200, ascentM: 860, updatedAtMs: 0, rev: 1,
            takenFrom: nil, sync: "")
        XCTAssertEqual(
            MessageChoice(route), MessageChoice(id: "r", title: "Runde", facts: "Wandern + MTB · 14,2 km · 860 hm"))
    }

    func testSearchingAmongTheChoices() {
        let all = [
            MessageChoice(id: "1", title: "Moosalm", facts: "Wandern · 11,8 km"),
            MessageChoice(id: "2", title: "Höhenweg", facts: "MTB · 9,6 km"),
        ]
        XCTAssertEqual(MessageChoice.found(all, "").map(\.id), ["1", "2"])
        XCTAssertEqual(MessageChoice.found(all, "  ").map(\.id), ["1", "2"])
        XCTAssertEqual(MessageChoice.found(all, "moos").map(\.id), ["1"])
        XCTAssertEqual(MessageChoice.found(all, "mtb HÖHEN").map(\.id), ["2"])
        XCTAssertEqual(MessageChoice.found(all, "moos mtb").map(\.id), [])
    }

    func testEmptyChoices() {
        XCTAssertEqual(ChoiceKind.tour.emptyText(all: 0), "Du hast noch keine Touren.")
        XCTAssertEqual(ChoiceKind.route.emptyText(all: 0), "Du hast noch keine gespeicherten Routen.")
        XCTAssertEqual(ChoiceKind.tour.emptyText(all: 3), "Nichts gefunden.")
        XCTAssertEqual(ChoiceKind.tour.attachment("t", withMedia: false), .tour("t", withMedia: false))
        XCTAssertEqual(ChoiceKind.route.attachment("r", withMedia: true), .route("r"))
        XCTAssertEqual(ChoiceKind.route.title(to: "Anna"), "Route an Anna senden")
    }

    // MARK: - One page at a time

    func testAPageFollowsOnceTheOtherIsGone() {
        var overlay = ChatOverlay()
        overlay.openPicker()
        XCTAssertEqual(overlay.current?.id, "picker")
        overlay.open(.pictures(PictureBatch(files(1))))
        XCTAssertNil(overlay.current, "the picker goes first")
        overlay.dismissed()
        XCTAssertEqual(overlay.current?.id, "pictures")
        overlay.close()
        XCTAssertNil(overlay.current)
        XCTAssertFalse(overlay.idle, "it still slides away")
        overlay.dismissed()
        XCTAssertNil(overlay.current)
        XCTAssertTrue(overlay.idle)
    }

    /// Copying many pictures takes seconds: what an earlier picker hands over after it was
    /// drawn down is none of the new one's.
    func testOnlyThePickerInFrontHandsPicturesOver() {
        var overlay = ChatOverlay()
        overlay.openPicker()
        guard case .picker(let first)? = overlay.current else { return XCTFail("no picker") }
        XCTAssertTrue(overlay.shows(picker: first))
        overlay.close()
        XCTAssertFalse(overlay.shows(picker: first))
        overlay.dismissed()
        overlay.openPicker()
        guard case .picker(let second)? = overlay.current else { return XCTFail("no second picker") }
        XCTAssertFalse(overlay.shows(picker: first))
        XCTAssertTrue(overlay.shows(picker: second))
        overlay.open(.point(.map))
        XCTAssertFalse(overlay.shows(picker: second))
    }

    /// A tapped notice waits while pictures taken or picked are handed over to their page.
    func testOverlayHoldsATapWhileHandingOver() {
        var overlay = ChatOverlay()
        XCTAssertFalse(overlay.holdsTap)
        overlay.open(.camera)
        XCTAssertTrue(overlay.holdsTap)
        // The picture is taken: the camera goes, its pictures wait for it.
        overlay.open(.pictures(PictureBatch(files(1))))
        XCTAssertNil(overlay.current)
        XCTAssertTrue(overlay.holdsTap)
        overlay.dismissed()
        XCTAssertTrue(overlay.holdsTap, "the pictures are not sent yet")
        overlay.close()
        XCTAssertTrue(overlay.holdsTap, "still sliding away")
        overlay.dismissed()
        XCTAssertFalse(overlay.holdsTap)
        // A picture of a message only shows: it closes for the tap.
        overlay.open(.point(.map))
        XCTAssertTrue(overlay.holdsTap)
        overlay.close()
        overlay.dismissed()
        XCTAssertFalse(overlay.holdsTap)
    }

    func testOpeningWhileAPageSlidesAway() {
        var overlay = ChatOverlay()
        overlay.open(.camera)
        overlay.close()
        overlay.open(.point(.map))
        XCTAssertNil(overlay.current)
        overlay.dismissed()
        XCTAssertEqual(overlay.current?.id, "point")
        overlay.close()
        overlay.close()
        overlay.dismissed()
        XCTAssertTrue(overlay.idle)
    }

    func testWhichPagesCoverTheScreen() {
        let look = MessageLook(message: message(point), content: .point)
        let covers: [ChatOver] = [.camera, .point(.here), .image(message(point)), .look(look)]
        let sheets: [ChatOver] = [.picker(1), .pictures(PictureBatch(files(1))), .choice(.tour, [])]
        XCTAssertTrue(covers.allSatisfy(\.coversScreen), "dragging a map must not close a sheet")
        XCTAssertFalse(sheets.contains(where: \.coversScreen))
        XCTAssertEqual(Set((covers + sheets).map(\.id)).count, 7)
    }

    // MARK: - The map

    func testWhatIsShownStaysClearOfThePanels() {
        let safe = MapMargins(top: 59, left: 0, bottom: 34, right: 0)
        let upright = MapMargins.clear(of: safe, low: false)
        XCTAssertGreaterThanOrEqual(upright.top, 59 + 130)
        XCTAssertGreaterThanOrEqual(upright.bottom, 34 + 68)
        // On the smallest iPhone something is left between them.
        XCTAssertLessThan(upright.top + upright.bottom, 667 - 200)
        let low = MapMargins.clear(of: MapMargins(top: 0, left: 59, bottom: 21, right: 59), low: true)
        XCTAssertGreaterThanOrEqual(low.left, 59 + MapMargins.lowPanelWidth)
        XCTAssertLessThan(low.top + low.bottom, 150)
    }

    /// The bar of the live position stands under the title; on a low screen beside the map.
    func testTheBarTakesRoomOnlyWhereItLiesOverTheMap() {
        let safe = MapMargins(top: 59, left: 0, bottom: 34, right: 0)
        let without = MapMargins.clear(of: safe, low: false)
        let with = MapMargins.clear(of: safe, low: false, bar: 54)
        XCTAssertEqual(with.top, without.top + 54)
        XCTAssertEqual([with.left, with.bottom, with.right], [without.left, without.bottom, without.right])
        XCTAssertEqual(
            MapMargins.clear(of: safe, low: true, bar: 54).top, MapMargins.clear(of: safe, low: true).top)
    }

    /// Shown in the middle of the view, then under the middle of what the panels leave free.
    func testWhatIsShownMovesToTheFreePart() {
        let size = CGSize(width: 400, height: 800)
        XCTAssertEqual(
            MapMargins(top: 50, left: 40, bottom: 50, right: 40).centre(of: size), CGPoint(x: 200, y: 400))
        // 70 more above than below: it moves 35 down, so the map's new middle lies 35 above the old one.
        XCTAssertEqual(
            MapMargins(top: 180, left: 40, bottom: 110, right: 40).centre(of: size), CGPoint(x: 200, y: 365))
        XCTAssertEqual(
            MapMargins(top: 0, left: 360, bottom: 0, right: 30).centre(of: size), CGPoint(x: 35, y: 400))
    }

    func testTheAreaAroundWhatIsShown() throws {
        XCTAssertNil(MapArea(around: []))
        let wide = try XCTUnwrap(
            MapArea(around: [
                LatLon(lat: 47.6, lon: 11.5), LatLon(lat: 47.5, lon: 11.7), LatLon(lat: 47.55, lon: 11.4),
            ]))
        XCTAssertEqual([wide.south, wide.west, wide.north, wide.east], [47.5, 11.4, 47.6, 11.7])
        // A single place or a line straight to the north still has some ground around it.
        let one = try XCTUnwrap(MapArea(around: [LatLon(lat: 47.5, lon: 11.5)]))
        XCTAssertEqual(one.north - one.south, 0.004, accuracy: 1e-9)
        XCTAssertEqual(one.east - one.west, 0.004, accuracy: 1e-9)
        XCTAssertEqual((one.north + one.south) / 2, 47.5, accuracy: 1e-9)
    }

    func testTheLineOfATourDecidesTheArea() throws {
        let line = [LatLon(lat: 47.60, lon: 11.50), LatLon(lat: 47.62, lon: 11.53)]
        let far = [LatLon(lat: 47.60, lon: 11.51), LatLon(lat: 48.0, lon: 11.9)]
        XCTAssertEqual(MapArea(line: line, dots: far), MapArea(around: line), "a photo far away does not count")
        XCTAssertEqual(MapArea(line: [], dots: far), MapArea(around: far), "without a line the photos decide")
        XCTAssertNil(MapArea(line: [], dots: []))
    }

    // MARK: - "Senden an …"

    func testWhatATourSends() {
        let media = ["photo", "photo", "voice", "text"].enumerated().map { index, kind in
            MediaItem(
                id: "\(index)", section: nil, kind: kind, source: "camera", timeMs: nil, lat: nil, lon: nil, file: nil,
                text: nil, transcribed: false, updatedMs: 0, fileState: "here")
        }
        let summary = TrackSummary(
            id: "t1", name: nil, activity: "hike", startedMs: 0, distanceM: 12_400, movingS: 0, ascentM: 980, sync: "",
            takenFrom: nil, counts: true)
        let view = TrackView(
            summary: summary, segments: [], descentM: nil, maxEleM: nil, avgMovingSpeedMps: nil, maxSpeedMps: nil,
            elapsedS: 0, sections: [], media: media,
            pointsHere: true, energy: .fixture())
        let what = SendWhat(view, title: "25.11.2026, 17:05")
        XCTAssertEqual(what.attachment, .tour("t1", withMedia: true))
        XCTAssertEqual(what.title, "25.11.2026, 17:05")
        XCTAssertEqual(what.facts, "Wandern · 12,4 km · 980 hm · 2 Fotos · 2 Notizen")
    }

    func testWhatARouteSends() {
        let route = SavedRoute(
            id: "r1", name: "Moosalm", profile: "hike+mtb", distanceM: 14_200, ascentM: 860, updatedAtMs: 0, rev: 1,
            takenFrom: "Anna", sync: "")
        let what = SendWhat(route)
        XCTAssertEqual(what.attachment, .route("r1"))
        XCTAssertEqual(what.title, "Moosalm")
        XCTAssertEqual(what.facts, "Wandern + MTB · 14,2 km · 860 hm")
    }

    func testWhatAPlaceSends() {
        let hit = SendWhat(lat: 47.61234, lon: 11.83456, name: "Moosalm", town: "Talbach")
        XCTAssertEqual(
            hit.attachment, .point(PointInput(lat: 47.61234, lon: 11.83456, name: "Moosalm", address: "Talbach")))
        XCTAssertEqual(hit.title, "Moosalm")
        XCTAssertEqual(hit.facts, "Talbach")
        // A town is not its own address.
        let town = SendWhat(lat: 47.61234, lon: 11.83456, name: "Talbach", town: "Talbach")
        XCTAssertEqual(town.facts, "47,61234, 11,83456")
        // Any place on the map.
        let place = SendWhat(lat: 47.61234, lon: 11.83456)
        XCTAssertEqual(
            place.attachment, .point(PointInput(lat: 47.61234, lon: 11.83456, name: "Kartenpunkt", address: nil)))
        XCTAssertEqual(place.title, "Kartenpunkt")
        XCTAssertEqual(place.facts, "47,61234, 11,83456")
    }

    func testWhatAPhotoSends() {
        let file = URL(fileURLWithPath: "/media/a.jpg")
        let what = SendWhat(photo: file, timeMs: 1_796_040_000_000, calendar: berlin)
        XCTAssertEqual(what.attachment, .picture(file))
        XCTAssertEqual(what.title, "📷 Bild")
        XCTAssertEqual(what.facts, "30.11.2026")
        XCTAssertEqual(SendWhat(photo: file, timeMs: nil).facts, "")
    }
}
