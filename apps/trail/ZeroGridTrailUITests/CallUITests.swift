import XCTest

/// Voice calls. With `-callFakes` nobody is called: Kim's phone "rings" after half a second and
/// is answered after one; with `-callFakeIncoming` Kim calls a second after the start. The page
/// of a call lies in a window of its own over everything else.
final class CallUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    private func launch() -> XCUIApplication {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-callFakes"])
        app.waitForStatus("map rendered") { $0.rendered }
        app.openMessages()
        app.openChatWithKim()
        return app
    }

    func testCallsAndHangsUp() {
        let app = launch()
        let start = app.buttons["call-start"]
        XCTAssertTrue(start.waitForExistence(timeout: 5))
        XCTAssertEqual(start.label, "Kim anrufen")
        start.tap()
        XCTAssertTrue(app.callPage.waitForExistence(timeout: 5))
        app.waitForTalk()

        let mute = app.buttons["call-mute"]
        XCTAssertFalse(mute.isSelected)
        mute.tap()
        app.waitUntil("muted", mute, NSPredicate(format: "selected == true"))

        app.buttons["call-hangup"].tap()
        XCTAssertTrue(app.callPage.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.callBar.exists)
        // The conversation below takes touches again.
        app.waitUntilHittable("the telephone", start)
        app.messagesBack()
    }

    func testMinimizedCallShowsTheBar() {
        let app = launch()
        XCTAssertFalse(app.callBar.exists)
        app.buttons["call-start"].tap()
        app.waitForTalk()
        app.minimizeCall()
        app.reopenCall("in a conversation")
        app.minimizeCall()

        app.messagesBack()
        app.buttons["messages-done"].tap()
        XCTAssertTrue(app.buttons["messages-done"].waitForNonExistence(timeout: 5))
        app.reopenCall("over the map")
        app.minimizeCall()

        app.openStatistics()
        app.reopenCall("in the statistics")
        // The page closed nothing below it.
        app.minimizeCall()
        app.waitUntilHittable("the statistics", app.buttons["stats-done"])

        app.frontCallButton("call-bar-hangup", "in the statistics").tap()
        XCTAssertTrue(app.callBar.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.callPage.exists)
    }

    func testAnswersAnIncomingCall() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-callFakeIncoming"])
        let answer = app.buttons["call-answer"]
        XCTAssertTrue(answer.waitForExistence(timeout: 20))
        XCTAssertTrue(app.staticTexts["Kim"].exists)
        XCTAssertFalse(app.buttons["call-hangup"].exists)
        answer.tap()
        app.waitForTalk()
        XCTAssertFalse(answer.exists)
        app.buttons["call-hangup"].tap()
        XCTAssertTrue(app.callPage.waitForNonExistence(timeout: 5))
    }

    func testDeclinesAnIncomingCall() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-callFakeIncoming"])
        let decline = app.buttons["call-decline"]
        XCTAssertTrue(decline.waitForExistence(timeout: 20))
        decline.tap()
        XCTAssertTrue(app.callPage.waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.callBar.exists)
    }

    func testNoButtonWithoutCalls() {
        let app = XCUIApplication.selftest(withMini: true, arguments: ["-messageFakes"])
        app.waitForStatus("map rendered") { $0.rendered }
        app.openMessages()
        app.openChatWithKim()
        XCTAssertTrue(app.buttons["messages-menu"].exists)
        XCTAssertFalse(app.buttons["call-start"].waitForExistence(timeout: 2))
    }
}

private extension XCUIApplication {
    var callPage: XCUIElement { descendants(matching: .any)["call-page"].firstMatch }
    /// Any bar, to tell whether one is there at all.
    var callBar: XCUIElement { descendants(matching: .any)["call-bar"].firstMatch }

    func openChatWithKim(file: StaticString = #filePath, line: UInt = #line) {
        let row = descendants(matching: .any)["messages-chat-1"]
        XCTAssertTrue(row.waitForExistence(timeout: 5), "Kim", file: file, line: line)
        row.tap()
        XCTAssertTrue(message(6).waitForExistence(timeout: 5), "the conversation", file: file, line: line)
    }

    /// Until the page counts the seconds.
    func waitForTalk(file: StaticString = #filePath, line: UInt = #line) {
        let state = staticTexts["call-state"]
        XCTAssertTrue(state.waitForExistence(timeout: 5), "call-state", file: file, line: line)
        waitUntil(
            "talking", state, NSPredicate(format: "label BEGINSWITH '0:0'"), timeout: 8, file: file, line: line)
    }

    /// The window of the call fades away for a moment and still lies above what is below it.
    func waitUntilHittable(
        _ what: String, _ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line
    ) {
        waitUntil(what, element, NSPredicate(format: "hittable == true"), file: file, line: line)
    }

    func minimizeCall(file: StaticString = #filePath, line: UInt = #line) {
        buttons["call-minimize"].tap()
        XCTAssertTrue(callPage.waitForNonExistence(timeout: 5), "the page went", file: file, line: line)
    }

    /// A tap on the words of the bar of the page in front.
    func reopenCall(_ place: String, file: StaticString = #filePath, line: UInt = #line) {
        frontCallButton("call-bar-open", place, file: file, line: line).tap()
        XCTAssertTrue(callPage.waitForExistence(timeout: 5), "the page \(place)", file: file, line: line)
    }

    /// The button of the bar in front: that of a page or the map below it cannot be hit.
    func frontCallButton(
        _ id: String, _ place: String, file: StaticString = #filePath, line: UInt = #line
    ) -> XCUIElement {
        let all = buttons.matching(identifier: id)
        let end = Date().addingTimeInterval(5)
        repeat {
            if let front = all.allElementsBoundByIndex.first(where: { $0.exists && $0.isHittable }) { return front }
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        } while Date() < end
        XCTFail("no \(id) that can be hit \(place)", file: file, line: line)
        return all.firstMatch
    }
}
