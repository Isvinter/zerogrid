import XCTest

/// "Nachrichten": the way in over the map, the list of conversations, a conversation and
/// a new one. With `-messageFakes` the messages come from an in-memory stand-in with the
/// contacts `kim` and `sam` and one conversation with Kim (six messages, two of them calls, the fifth not
/// sent, the last unread). The tests do not rely on the day labels ("Heute", "Gestern"),
/// which follow the clock, nor on catching a message while it waits for the server.
final class MessagesUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// Without an account the page says so and leads to the account page of the settings.
    func testSignedOutLeadsToTheAccount() {
        let app = XCUIApplication.selftest(withMini: true)
        app.waitForStatus("map rendered") { $0.rendered }

        app.openMessages()
        XCTAssertTrue(
            app.staticTexts["Melde dich an einem Server an, um Nachrichten zu schreiben."].waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["messages-new"].exists, "nothing to write without an account")
        app.buttons["messages-to-account"].tap()

        XCTAssertTrue(app.buttons["messages-done"].waitForNonExistence(timeout: 5), "the page went")
        XCTAssertTrue(app.textFields["account-login"].waitForExistence(timeout: 5), "the account page")
        XCTAssertEqual(app.sheetMarker.value as? String, "full")
    }

    /// The count on the map, the list, reading, a message not sent tried again,
    /// writing, and at last the conversation emptied.
    func testAConversation() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-messageFakes"])
        app.waitForStatus("map rendered") { $0.rendered }

        let badge = app.descendants(matching: .any)["messages-badge"]
        XCTAssertTrue(badge.waitForExistence(timeout: 10), "the count on the way in")
        XCTAssertEqual(badge.label, "1")

        app.openMessages()
        let row = app.descendants(matching: .any)["messages-chat-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.staticTexts["Kim"].exists, row.debugDescription)
        XCTAssertTrue(row.staticTexts["Bin am Parkplatz"].exists, "the preview")
        let rowBadge = app.descendants(matching: .any)["messages-chat-badge-1"]
        XCTAssertTrue(rowBadge.exists)
        XCTAssertEqual(rowBadge.label, "1")
        XCTAssertFalse(app.descendants(matching: .any)["messages-chat-2"].exists)

        // Opened, the message counts as read: back in the list its count is gone.
        row.tap()
        XCTAssertTrue(app.message(6).waitForExistence(timeout: 5))
        XCTAssertEqual(app.message(6).label, "Bin am Parkplatz")
        app.messagesBack()
        XCTAssertTrue(rowBadge.waitForNonExistence(timeout: 5), "read")
        row.tap()
        XCTAssertTrue(app.message(6).waitForExistence(timeout: 5))

        // The message that was not sent: the reason, and sent again.
        XCTAssertEqual(app.message(5).value as? String, "failed")
        XCTAssertTrue(app.staticTexts["Nicht gesendet – Empfänger nicht erreichbar"].exists)
        app.buttons["message-retry-5"].tap()
        app.waitUntil("message 5 no longer failed", app.message(5), NSPredicate(format: "value != 'failed'"))
        XCTAssertFalse(app.buttons["message-retry-5"].exists)

        // Writing: the last bubble holds the text, the field is empty and "Senden" locked.
        let send = app.buttons["messages-send"]
        XCTAssertFalse(send.isEnabled, "nothing typed")
        app.typeMessage("Hallo")
        XCTAssertTrue(send.isEnabled)
        send.tap()
        XCTAssertTrue(app.message(7).waitForExistence(timeout: 5))
        XCTAssertEqual(app.message(7).label, "Hallo")
        XCTAssertFalse(app.messageInput.value as? String == "Hallo", "the field is empty")
        XCTAssertFalse(send.isEnabled, "an empty field locks Senden")

        // "Unterhaltung leeren": back in the list, which is empty now.
        app.buttons["messages-menu"].tap()
        let clear = app.buttons["messages-clear"]
        XCTAssertTrue(clear.waitForExistence(timeout: 5))
        clear.tap()
        // iOS 27 nests the button of a confirmation dialog in a second one with the same identifier.
        let confirm = app.buttons["messages-clear-confirm"].firstMatch
        XCTAssertTrue(confirm.waitForExistence(timeout: 5), "asked first")
        confirm.tap()
        XCTAssertTrue(app.staticTexts["messages-empty"].waitForExistence(timeout: 5))
        XCTAssertFalse(row.exists)
    }

    /// "Neue Nachricht" offers only whom one has no conversation with; the new
    /// conversation then stands first in the list.
    func testANewConversation() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-messageFakes"])
        app.waitForStatus("map rendered") { $0.rendered }
        app.openMessages()
        XCTAssertTrue(app.descendants(matching: .any)["messages-chat-1"].waitForExistence(timeout: 5))

        app.buttons["messages-new"].tap()
        XCTAssertTrue(app.staticTexts["An wen möchtest du schreiben?"].waitForExistence(timeout: 5))
        let sam = app.buttons["messages-contact-1"]
        XCTAssertTrue(sam.waitForExistence(timeout: 5))
        XCTAssertTrue(sam.label.contains("Sam"), sam.label)
        XCTAssertFalse(app.buttons["messages-contact-2"].exists, "Kim has a conversation already")
        sam.tap()

        XCTAssertTrue(app.messageInput.waitForExistence(timeout: 5))
        XCTAssertFalse(app.message(1).exists, "an empty conversation")
        app.typeMessage("Hallo Sam")
        app.buttons["messages-send"].tap()
        XCTAssertTrue(app.message(1).waitForExistence(timeout: 5))
        XCTAssertEqual(app.message(1).label, "Hallo Sam")

        app.messagesBack()
        let first = app.descendants(matching: .any)["messages-chat-1"]
        let second = app.descendants(matching: .any)["messages-chat-2"]
        XCTAssertTrue(second.waitForExistence(timeout: 5), "two conversations")
        XCTAssertTrue(first.staticTexts["Sam"].exists, "the newest first: \(first.debugDescription)")
        XCTAssertTrue(second.staticTexts["Kim"].exists)
    }
}

/// Also for `AttachmentsUITests` and `LiveUITests`.
extension XCUIApplication {
    /// Taps the way in over the map and waits for the page.
    func openMessages(file: StaticString = #filePath, line: UInt = #line) {
        let open = buttons["messages-open"]
        XCTAssertTrue(open.waitForExistence(timeout: 10), "messages-open", file: file, line: line)
        open.tap()
        XCTAssertTrue(buttons["messages-done"].waitForExistence(timeout: 5), "Fertig", file: file, line: line)
    }

    /// The bubble of the `n`-th message of the open conversation, counted from the top.
    func message(_ n: Int) -> XCUIElement {
        descendants(matching: .any)["message-\(n)"]
    }

    /// The input of a conversation; a field of several lines may be a text view.
    var messageInput: XCUIElement {
        descendants(matching: .any)["messages-input"].firstMatch
    }

    func typeMessage(_ text: String, file: StaticString = #filePath, line: UInt = #line) {
        let field = messageInput
        XCTAssertTrue(field.waitForExistence(timeout: 5), "messages-input", file: file, line: line)
        field.tap()
        field.typeText(text)
    }

    /// Opens "+" and taps the entry `id` (`camera`, `images`, `here`, `live`, `point`, `tour`, `route`).
    func plus(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let plus = buttons["messages-plus"]
        XCTAssertTrue(plus.waitForExistence(timeout: 5), "messages-plus", file: file, line: line)
        plus.tap()
        let entry = buttons["messages-plus-\(id)"]
        XCTAssertTrue(entry.waitForExistence(timeout: 5), "messages-plus-\(id)", file: file, line: line)
        entry.tap()
    }

    /// "‹ Nachrichten": from a conversation back to the list.
    func messagesBack(file: StaticString = #filePath, line: UInt = #line) {
        let back = navigationBars.buttons["Nachrichten"]
        XCTAssertTrue(back.waitForExistence(timeout: 5), "‹ Nachrichten", file: file, line: line)
        back.tap()
        XCTAssertTrue(buttons["messages-new"].waitForExistence(timeout: 5), "the list", file: file, line: line)
    }

    func waitUntil(
        _ what: String, _ element: XCUIElement, _ predicate: NSPredicate, timeout: TimeInterval = 5,
        file: StaticString = #filePath, line: UInt = #line
    ) {
        let expectation = XCTNSPredicateExpectation(predicate: predicate, object: element)
        XCTAssertEqual(XCTWaiter().wait(for: [expectation], timeout: timeout), .completed, what, file: file, line: line)
    }
}
