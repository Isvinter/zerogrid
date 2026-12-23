import XCTest
@testable import ZeroGridTrail

/// How the notification extension fetches the preview of a wake-up and what it
/// makes of it. The server is played by a script with a clock that only moves
/// when the extension waits or asks.
final class WakePreviewTests: XCTestCase {
    private let wake = "0123456789abcdef0123456789abcdef"
    private let key = String(repeating: "ab", count: 32)
    private lazy var access = WakeAccess(server: "http://192.168.2.45:8443/", previewKey: key)

    private func preview(name: String = "Anna", text: String = "Bin am Parkplatz", attachment: String? = nil)
        -> WakePreview {
        WakePreview(
            from: "7f1c0000-0000-4000-8000-000000000001", name: name,
            chat: "7f1c0000-0000-4000-8000-000000000002", text: text, attachment: attachment)
    }

    /// Answers in turn; when the script is used up, the server is not reached.
    /// Each question costs the time the request allows, as if the line hung.
    private final class Server {
        var answers: [WakeAnswer]
        var requests: [URLRequest] = []
        var clock = Date(timeIntervalSince1970: 1_000_000)
        var waited: [TimeInterval] = []

        init(_ answers: [WakeAnswer]) { self.answers = answers }

        var fetch: WakeFetch {
            WakeFetch(
                ask: { request in
                    self.requests.append(request)
                    self.clock += request.timeoutInterval
                    return self.answers.isEmpty ? .failed : self.answers.removeFirst()
                },
                sleep: { seconds in
                    self.waited.append(seconds)
                    self.clock += seconds
                },
                now: { self.clock })
        }
    }

    func testSecondTryAnswers() async {
        let server = Server([.failed, .preview(preview())])
        let start = server.clock

        let got = await server.fetch.run(access, wake: wake)

        XCTAssertEqual(got?.name, "Anna")
        XCTAssertEqual(got?.text, "Bin am Parkplatz")
        XCTAssertEqual(server.requests.count, 2)
        XCTAssertEqual(server.waited, [0.5])
        XCTAssertEqual(server.requests.map(\.timeoutInterval), [3, 3])
        XCTAssertEqual(server.clock.timeIntervalSince(start), 6.5, accuracy: 0.001)
    }

    /// A deleted message, a changed key, an unknown wake: the answer will not change.
    func testNotFoundStopsAtOnce() async {
        let server = Server([.notFound, .preview(preview())])

        let got = await server.fetch.run(access, wake: wake)

        XCTAssertNil(got)
        XCTAssertEqual(server.requests.count, 1)
        XCTAssertEqual(server.waited, [])
    }

    func testGivesUpAfterFifteenSeconds() async {
        let server = Server([])
        let start = server.clock

        let got = await server.fetch.run(access, wake: wake)

        XCTAssertNil(got)
        // 3 + 0.5 + 3 + 0.5 + 3 + 0.5 + 3 + 0.5, then the last second.
        XCTAssertEqual(server.requests.map(\.timeoutInterval), [3, 3, 3, 3, 1])
        XCTAssertEqual(server.clock.timeIntervalSince(start), 15, accuracy: 0.001)
    }

    func testKeyTravelsInTheHeaderOnly() async {
        for address in ["http://192.168.2.45:8443/", "http://192.168.2.45:8443"] {
            let server = Server([.preview(preview())])

            _ = await server.fetch.run(WakeAccess(server: address, previewKey: key), wake: wake)

            let request = server.requests.first
            XCTAssertEqual(
                request?.url?.absoluteString, "http://192.168.2.45:8443/api/v1/push/preview/\(wake)", address)
            XCTAssertEqual(request?.httpMethod, "GET")
            XCTAssertEqual(request?.value(forHTTPHeaderField: "Authorization"), "Bearer \(key)")
            XCTAssertFalse(request?.url?.absoluteString.contains(key) ?? true)
        }
    }

    /// The wake goes into the address: anything but 32 hex digits is not asked for.
    func testOddWakeAsksNobody() async {
        for odd in ["", "0123", wake + "0", "../../api/v1/sync/0123456789ab", "0123456789abcdef0123456789abcdeg"] {
            let server = Server([.preview(preview())])

            let got = await server.fetch.run(access, wake: odd)

            XCTAssertNil(got, odd)
            XCTAssertEqual(server.requests.count, 0, odd)
        }
    }

    func testNoAddressAsksNobody() async {
        let server = Server([.preview(preview())])

        let got = await server.fetch.run(WakeAccess(server: "", previewKey: key), wake: wake)

        XCTAssertNil(got)
        XCTAssertEqual(server.requests.count, 0)
    }

    func testTitleAndBody() {
        XCTAssertEqual(WakeText.title(preview()), "Anna")
        XCTAssertEqual(WakeText.body(preview()), "Bin am Parkplatz")

        XCTAssertEqual(WakeText.body(preview(text: "", attachment: "image")), "📷 Bild")
        XCTAssertEqual(WakeText.body(preview(text: "Schau mal", attachment: "image")), "Schau mal")
        XCTAssertEqual(WakeText.body(preview(text: "", attachment: "tour")), "Tour")
        XCTAssertEqual(WakeText.body(preview(text: "", attachment: "live_end")), "Live-Standort beendet")
        // Neither text nor attachment: what Apple brought.
        XCTAssertEqual(WakeText.body(preview(text: "", attachment: nil)), "Neue Nachricht")

        XCTAssertEqual(WakeText.title(preview(name: "")), "Unbekannt")
    }

    func testUnknownKindReadsAsAttachment() {
        XCTAssertEqual(AttachmentWords.word("unknown"), "Anhang")
        XCTAssertEqual(AttachmentWords.word("hologram"), "Anhang")
        XCTAssertEqual(WakeText.body(preview(text: "", attachment: "hologram")), "Anhang")
    }

    /// The words are those of the list of conversations (`MessageTexts.word`).
    func testWordsOfTheList() {
        XCTAssertEqual(AttachmentWords.word("image"), "📷 Bild")
        XCTAssertEqual(AttachmentWords.word("point"), "📍 Kartenpunkt")
        XCTAssertEqual(AttachmentWords.word("route"), "Route")
        XCTAssertEqual(AttachmentWords.word("tour"), "Tour")
        XCTAssertEqual(AttachmentWords.word("live"), "📍 Live-Standort")
        XCTAssertEqual(AttachmentWords.word("live_end"), "Live-Standort beendet")
        XCTAssertEqual(AttachmentWords.word("call"), "📞 Anruf")
        XCTAssertEqual(AttachmentWords.word("call_missed"), "📞 Verpasster Anruf")
    }

    /// The answer of the server as `WakePreview` in `crates/core-sync/src/wire.rs` writes it.
    func testDecodesTheServersAnswer() throws {
        let json = """
            {"from":"7f1c0000-0000-4000-8000-000000000001","name":"Anna",\
            "chat":"7f1c0000-0000-4000-8000-000000000002","text":"","attachment":"image"}
            """
        let got = try JSONDecoder().decode(WakePreview.self, from: Data(json.utf8))
        XCTAssertEqual(got.chat, "7f1c0000-0000-4000-8000-000000000002")
        XCTAssertEqual(got.attachment, "image")

        let none = #"{"from":"a","name":"","chat":"c","text":"Hallo","attachment":null}"#
        XCTAssertNil(try JSONDecoder().decode(WakePreview.self, from: Data(none.utf8)).attachment)
    }

    func testKeysOfTheNotice() {
        XCTAssertEqual(WakeText.peerKey, "peer")
        XCTAssertEqual(WakeText.wakeKey, "wake")
    }
}
