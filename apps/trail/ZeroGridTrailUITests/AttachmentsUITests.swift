import XCTest

/// Attachments in a conversation. With `-messageAttachmentFakes` Lea has sent a picture
/// ("Blick vom Gipfel"), the place "Hütte", a route that is not on this iPhone yet and
/// a tour with three of its six photos and notes here; hers is the second conversation.
/// Taking over changes only the conversation there, so nothing here opens a tour. With
/// `-media-fakes` the camera and the photo library are stand-ins.
final class AttachmentsUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    private let fakes = ["-messageAttachmentFakes", "-media-fakes"]

    private func lea() -> XCUIApplication {
        let app = XCUIApplication.selftest(withMini: true, arguments: fakes)
        app.waitForStatus("map rendered") { $0.rendered }
        return openLea(app)
    }

    /// The conversation with Lea, open.
    private func openLea(_ app: XCUIApplication) -> XCUIApplication {
        app.openMessages()
        let row = app.descendants(matching: .any)["messages-chat-2"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.staticTexts["Lea"].exists, row.debugDescription)
        row.tap()
        XCTAssertTrue(app.message(4).waitForExistence(timeout: 5))
        return app
    }

    /// The picture large and closed again; the place on the map and back to the same
    /// conversation; the route is fetched first and opens by itself.
    func testLooksAtWhatCame() {
        let app = lea()
        let picture = app.buttons["message-image-1"]
        app.scrollUp(to: picture)
        XCTAssertEqual(picture.label, "Bild von Lea")
        XCTAssertTrue(app.staticTexts["Blick vom Gipfel"].exists, "the text below the picture")
        picture.tap()
        let large = app.descendants(matching: .any)["message-image-full"].firstMatch
        XCTAssertTrue(large.waitForExistence(timeout: 5))
        app.buttons["Schließen"].tap()
        XCTAssertTrue(large.waitForNonExistence(timeout: 5))

        app.scrollUp(to: app.buttons["message-look-2"])
        app.buttons["message-look-2"].tap()
        let back = app.buttons["message-map-back"]
        XCTAssertTrue(back.waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Punkt von Lea: Hütte"].exists)
        XCTAssertEqual(app.buttons["message-map-action"].label, "Route hierher")
        back.tap()
        XCTAssertTrue(back.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["message-look-2"].isHittable, "the same place of the conversation")

        app.buttons["message-look-3"].tap()
        XCTAssertTrue(back.waitForExistence(timeout: 10), "fetched, then opened")
        XCTAssertTrue(app.staticTexts["Route von Lea: Runde über den Sattel"].exists)
        XCTAssertEqual(app.buttons["message-map-action"].label, "Übernehmen")
        back.tap()
        XCTAssertTrue(back.waitForNonExistence(timeout: 5))
    }

    func testTakesATourOver() {
        let app = lea()
        XCTAssertTrue(app.staticTexts["3 von 6 Fotos und Notizen sind da"].exists)
        let take = app.buttons["message-take-4"]
        XCTAssertEqual(take.label, "Übernehmen")
        take.tap()
        XCTAssertTrue(
            app.staticTexts["Übernommen – 3 Fotos oder Notizen fehlen noch"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["message-reveal-4"].exists)
        XCTAssertFalse(take.exists, "nothing that could be added now")
    }

    /// "Bilder …": the choice is confirmed, the typed text goes along and the field is empty.
    func testSendsPictures() {
        let app = lea()
        app.typeMessage("Von gestern")
        app.plus("images")
        let choose = app.buttons["picker-choose"]
        XCTAssertTrue(choose.waitForExistence(timeout: 5))
        choose.tap()
        let send = app.buttons["picture-send"]
        XCTAssertTrue(send.waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Dein Text geht mit: „Von gestern“"].exists)
        XCTAssertTrue(app.buttons["picture-remove-1"].exists)
        send.tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 10), "closes once it is sent")
        XCTAssertTrue(app.buttons["message-image-5"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.buttons["message-image-5"].label, "Dein Bild")
        XCTAssertTrue(app.staticTexts["Von gestern"].exists)
        XCTAssertFalse(app.messageInput.value as? String == "Von gestern", "the field is empty")
        XCTAssertFalse(app.buttons["messages-send"].isEnabled)
    }

    /// Of three pictures the first is taken out by its "✕", over which the second must not
    /// lie; the other two are sent.
    func testTakesAPictureOut() {
        let app = lea()
        app.plus("images")
        let choose = app.buttons["picker-choose-three"]
        XCTAssertTrue(choose.waitForExistence(timeout: 5))
        choose.tap()
        let third = app.buttons["picture-remove-3"]
        XCTAssertTrue(third.waitForExistence(timeout: 5))
        app.buttons["picture-remove-1"].tap()
        XCTAssertTrue(third.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["picture-remove-2"].exists)
        let send = app.buttons["picture-send"]
        send.tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 10))
        XCTAssertTrue(app.message(6).waitForExistence(timeout: 5))
        XCTAssertFalse(app.message(7).exists)
    }

    /// The camera closes after the first picture. The last picture taken out closes the
    /// page, and nothing is sent.
    func testSendsACameraPicture() {
        let app = lea()
        let shutter = app.buttons["camera-shutter"]
        let send = app.buttons["picture-send"]
        app.plus("camera")
        XCTAssertTrue(shutter.waitForExistence(timeout: 5))
        shutter.tap()
        XCTAssertTrue(send.waitForExistence(timeout: 5))
        XCTAssertFalse(shutter.exists)
        app.buttons["picture-remove-1"].tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.message(5).exists)

        app.plus("camera")
        XCTAssertTrue(shutter.waitForExistence(timeout: 5))
        shutter.tap()
        XCTAssertTrue(send.waitForExistence(timeout: 5))
        send.tap()
        XCTAssertTrue(app.buttons["message-image-5"].waitForExistence(timeout: 10))
        // Neither in "Fotos" nor among the photos of the app.
        app.messagesBack()
        app.buttons["messages-done"].tap()
        let status = app.waitForStatus("the map again") { $0.rendered }
        XCTAssertEqual(status.int("library"), 0)
        XCTAssertEqual(status.int("media_files"), 0)
    }

    func testSendsAPoint() {
        let app = lea()
        app.plus("point")
        XCTAssertTrue(app.descendants(matching: .any)["point-pin"].firstMatch.waitForExistence(timeout: 5))
        let name = app.textFields["point-name"]
        XCTAssertEqual(name.value as? String, "Kartenpunkt")
        // A tap beside the pin chooses that place: it glides under the pin.
        app.place(0.3, 0.35).tap()
        Thread.sleep(forTimeInterval: 1.5)
        XCTAssertEqual(name.value as? String, "Kartenpunkt")
        name.tap()
        name.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 11) + "Treffpunkt\n")
        let send = app.buttons["point-send"]
        send.tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 5))
        let card = app.otherElements["message-5"]  // the card merges into its bubble on iOS 27
        XCTAssertTrue(card.waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Treffpunkt"].exists, card.debugDescription)
        XCTAssertFalse(card.staticTexts["47,57500, 11,55000"].exists, "the tapped place, not the middle")
        XCTAssertTrue(app.buttons["message-route-here-5"].exists)
    }

    /// "Mein Standort" begins at the position of the GPS, here that of a replayed walk.
    func testSendsTheOwnPosition() {
        let app = XCUIApplication.replaying(arguments: fakes)
        app.waitForStatus("map rendered") { $0.rendered }
        _ = openLea(app)
        app.plus("here")
        let name = app.textFields["point-name"]
        XCTAssertTrue(name.waitForExistence(timeout: 5))
        app.waitUntil("found", name, NSPredicate(format: "value == %@", "Mein Standort"), timeout: 15)
        XCTAssertFalse(app.staticTexts["Dein Standort ist nicht bekannt."].exists)
        let send = app.buttons["point-send"]
        send.tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 5))
        let card = app.otherElements["message-5"]  // the card merges into its bubble on iOS 27
        XCTAssertTrue(card.waitForExistence(timeout: 5))
        XCTAssertTrue(card.staticTexts["Mein Standort"].exists, card.debugDescription)
    }

    /// A recorded tour is chosen and sent. The stand-in does not know its name.
    func testSendsATour() {
        let app = XCUIApplication.replaying(arguments: fakes)
        app.waitForStatus("map rendered") { $0.rendered }
        app.recordWalk()
        _ = openLea(app)
        app.plus("tour")
        let row = app.buttons["choice-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["choice-2"].exists)
        let send = app.buttons["choice-send"]
        XCTAssertFalse(send.isEnabled, "none is chosen yet")
        row.tap()
        XCTAssertTrue(row.isSelected)
        XCTAssertTrue(send.isEnabled)
        send.tap()
        XCTAssertTrue(send.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["message-look-5"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["message-take-5"].exists, "one's own is not taken over")
    }

    /// Without tours the page says so and offers nothing to send.
    func testChoosesATour() {
        let app = lea()
        app.plus("tour")
        XCTAssertTrue(app.staticTexts["Tour an Lea senden"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Du hast noch keine Touren."].exists)
        XCTAssertFalse(app.buttons["choice-1"].exists)
        XCTAssertFalse(app.buttons["choice-send"].exists)
        app.buttons["choice-cancel"].tap()
        XCTAssertTrue(app.buttons["messages-plus"].waitForExistence(timeout: 5))
    }

    // MARK: - "Senden an …"

    /// Chooses Kim in the open sheet, sends, and waits until the sheet closed by itself.
    private func sendToKim(_ app: XCUIApplication) {
        let kim = app.buttons["send-to-contact-1"]
        XCTAssertTrue(kim.waitForExistence(timeout: 5))
        XCTAssertTrue(kim.label.contains("Kim"), kim.label)
        let send = app.buttons["send-to-go"]
        XCTAssertFalse(send.isEnabled, "nobody is chosen yet")
        kim.tap()
        XCTAssertTrue(kim.isSelected)
        send.tap()
        let sent = app.staticTexts["An Kim gesendet"]
        XCTAssertTrue(sent.waitForExistence(timeout: 5))
        XCTAssertTrue(sent.waitForNonExistence(timeout: 10), "closes by itself")
    }

    /// A finger held on the map offers the place and sets no waypoint, in both modes; the
    /// place goes to Kim.
    func testSendsAPlaceFromTheMap() {
        let app = XCUIApplication.planning(arguments: ["-messageFakes"])
        app.place(0.5, 0.45).press(forDuration: 1)
        let sendTo = app.buttons["point-send-to"]
        XCTAssertTrue(sendTo.waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["point-title"].label, "Punkt auf der Karte")
        XCTAssertEqual(sendTo.label, "Punkt senden an …")
        sendTo.tap()
        // One element for the sign, the name and the facts.
        let what = app.descendants(matching: .any)["send-to-what"].firstMatch
        XCTAssertTrue(what.waitForExistence(timeout: 5))
        XCTAssertTrue(what.label.contains("Kartenpunkt"), what.label)
        XCTAssertFalse(app.switches["send-to-media"].exists, "only for tours")
        sendToKim(app)
        app.waitForStatus("no waypoint from the finger") { $0.int("waypoints") == 0 }

        app.buttons["point-close"].tap()
        XCTAssertTrue(sendTo.waitForNonExistence(timeout: 5))
        app.buttons["mode-sections"].tap()
        app.waitForStatus("sections") { $0.values["mode"] == "sections" }
        app.place(0.5, 0.45).press(forDuration: 1)
        XCTAssertTrue(sendTo.waitForExistence(timeout: 5), "also in the other mode")
    }

    /// With the search open a held finger offers nothing and sets nothing.
    func testHoldingTheMapDuringTheSearch() {
        let app = XCUIApplication.planning(arguments: ["-messageFakes"])
        app.textFields["search-field"].tap()
        let close = app.buttons["search-close"]
        XCTAssertTrue(close.waitForExistence(timeout: 5))
        // Between the choices below the field and the keyboard.
        app.place(0.5, 0.5).press(forDuration: 1)
        XCTAssertFalse(app.buttons["point-send-to"].waitForExistence(timeout: 2))
        XCTAssertTrue(close.exists, "the search is still open")
        app.waitForStatus("no waypoint") { $0.int("waypoints") == 0 }

        close.tap()
        XCTAssertTrue(close.waitForNonExistence(timeout: 5))
        app.place(0.5, 0.5).press(forDuration: 1)
        XCTAssertTrue(app.buttons["point-send-to"].waitForExistence(timeout: 5), "offered again")
    }

    func testSendsARoute() {
        let app = XCUIApplication.planning(arguments: ["-messageFakes"])
        app.setWaypoints([(0.3, 0.38), (0.7, 0.45)])
        app.waitForPlan(waypoints: 2)
        app.pullSheet(by: -250)
        app.saveRoute()
        app.waitForStatus("route saved") { $0.int("routes") == 1 }
        app.showSavedRoutes()
        app.buttons["route-row-1"].tap()
        let sendTo = app.buttons["route-send-to-1"]
        XCTAssertTrue(sendTo.waitForExistence(timeout: 5))
        sendTo.tap()
        sendToKim(app)
        XCTAssertTrue(sendTo.waitForExistence(timeout: 5), "the row is still open")
    }

    /// The switch on the page "Konto" stays after a restart.
    func testFullPicturesSwitchIsKept() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-accountFake"])
        app.waitForStatus("map rendered") { $0.rendered }
        func openSwitch(_ app: XCUIApplication) -> XCUIElement {
            app.openTab("settings")
            let entry = app.descendants(matching: .any)["account-entry"].firstMatch
            XCTAssertTrue(entry.waitForExistence(timeout: 5))
            entry.tap()
            let full = app.switches["messages-full-pictures"]
            app.revealInSheet(full)
            return full
        }
        let before = openSwitch(app)
        XCTAssertEqual(before.value as? String, "0")
        app.flip(before)
        XCTAssertEqual(before.value as? String, "1")
        app.settingsBack()
        XCTAssertEqual(openSwitch(app).value as? String, "1", "read again")
        app.terminate()

        let again = XCUIApplication()
        again.launchArguments = ["-selftest", "-accountFake"]
        again.launch()
        again.waitForStatus("map rendered again") { $0.rendered }
        let after = openSwitch(again)
        expectation(for: NSPredicate(format: "value == %@", "1"), evaluatedWith: after)
        waitForExpectations(timeout: 5)
    }
}

private extension XCUIApplication {
    /// Opens "+" and taps the entry `id` (`camera`, `images`, `here`, `point`, `tour`, `route`).
    func plus(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let plus = buttons["messages-plus"]
        XCTAssertTrue(plus.waitForExistence(timeout: 5), "messages-plus", file: file, line: line)
        plus.tap()
        let entry = buttons["messages-plus-\(id)"]
        XCTAssertTrue(entry.waitForExistence(timeout: 5), "messages-plus-\(id)", file: file, line: line)
        entry.tap()
    }

    /// Scrolls towards the beginning of the conversation until `element` can be tapped.
    func scrollUp(to element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        for _ in 0..<6 where !(element.exists && element.isHittable) {
            coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.4))
                .press(forDuration: 0.05, thenDragTo: coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.65)))
        }
        XCTAssertTrue(element.isHittable, "\(element)", file: file, line: line)
    }
}
