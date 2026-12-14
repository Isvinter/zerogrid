import CoreGraphics
import XCTest
@testable import ZeroGridTrail

/// Whom to send to, what stands at a name, and how the signs of people on the map
/// keep out of each other's way.
final class LiveRulesTests: XCTestCase {
    private let now = Date(timeIntervalSince1970: 1_800_000_000)
    private var nowMs: Int64 { Int64(now.timeIntervalSince1970 * 1000) }

    private func contact(_ id: String, listed: Bool = true) -> MessageContact {
        MessageContact(id: id, name: id, listed: listed)
    }

    // MARK: Whom to

    func testFromAConversationTheOtherIsChosen() {
        XCTAssertEqual(LiveChoice(peer: "kim", running: []).chosen, ["kim"])
        XCTAssertEqual(LiveChoice(peer: "kim", running: ["sam"]).chosen, ["kim", "sam"])
        XCTAssertEqual(LiveChoice(peer: nil, running: ["sam"]).chosen, ["sam"])
        XCTAssertEqual(LiveChoice(peer: nil, running: []).chosen, [])
        XCTAssertEqual(LiveChoice(peer: nil, running: []).duration, .hour)
    }

    /// Only who can be seen and ticked on the page gets it, in its order.
    func testOnlyThoseOnThePageAreRecipients() {
        var choice = LiveChoice(peer: "sam", running: ["gone", "unknown"])
        choice.toggle("kim")
        let contacts = [contact("kim"), contact("lea"), contact("gone", listed: false), contact("sam")]
        XCTAssertEqual(choice.recipients(among: contacts), ["kim", "sam"])
        choice.toggle("kim")
        XCTAssertEqual(choice.recipients(among: contacts), ["sam"])
        XCTAssertEqual(choice.recipients(among: []), [], "another account: nobody")
    }

    // MARK: At the name

    private func person(_ user: String) -> LivePositionInfo {
        LivePositionInfo(
            user: user, name: user, lat: 47.5, lon: 11.5, accuracyM: nil, courseDeg: nil, atMs: nowMs, untilMs: nil)
    }

    private func message(
        _ attachment: AttachmentInfo?, fromMe: Bool = false
    ) -> MessageInfo {
        MessageInfo(
            id: "m", fromMe: fromMe, text: "", attachment: attachment, sentAtMs: nowMs - 60_000, state: "sent",
            reason: "", filesWaiting: 0)
    }

    func testTheButtonIsThereOnlyWhileTheOtherSends() {
        func atName(_ people: [LivePositionInfo], _ messages: [MessageInfo]) -> LiveAtName? {
            LiveAtName(of: "kim", people: people, messages: messages, now: now)
        }
        let hour = AttachmentInfo.live(begins: true, untilMs: nowMs + 3_600_000, running: true)
        let open = AttachmentInfo.live(begins: true, untilMs: nil, running: true)
        let over = AttachmentInfo.live(begins: true, untilMs: nowMs - 1, running: true)
        let ended = AttachmentInfo.live(begins: true, untilMs: nil, running: false)
        let end = AttachmentInfo.live(begins: false, untilMs: nil, running: true)

        XCTAssertEqual(atName([person("sam"), person("kim")], []), .position(person("kim")))
        XCTAssertEqual(atName([person("kim")], [message(hour)]), .position(person("kim")))
        XCTAssertEqual(atName([person("sam")], [message(hour)]), .begun(untilMs: nowMs + 3_600_000))
        XCTAssertEqual(atName([], [message(nil), message(open), message(nil)]), .begun(untilMs: nil))
        XCTAssertNil(atName([person("sam")], []))
        XCTAssertNil(atName([], [message(over)]), "the conversation was read before it ended")
        XCTAssertNil(atName([], [message(ended), message(end), message(.unknown)]))
        XCTAssertNil(atName([], [message(hour, fromMe: true)]), "the own one has the bar")
    }

    // MARK: On the map

    private func mark(_ x: CGFloat, _ y: CGFloat, width: CGFloat = 100, radius: CGFloat = 16) -> LiveMark {
        LiveMark(at: CGPoint(x: x, y: y), radius: radius, width: width)
    }

    /// Of two close together the northern one has its label above its dot.
    func testTheNorthernLabelGoesAbove() {
        XCTAssertEqual(LiveSigns.above([mark(162, 446), mark(180, 470)]), [true, false])
        XCTAssertEqual(LiveSigns.above([mark(180, 470), mark(162, 446)]), [false, true])
        XCTAssertEqual(LiveSigns.above([mark(100, 100), mark(100, 100)]), [true, false], "only one of them")
        XCTAssertEqual(LiveSigns.above([mark(100, 100), mark(190, 105)]), [true, false], "labels side by side")
        XCTAssertEqual(LiveSigns.above([mark(100, 100), mark(210, 105)]), [false, false])
        XCTAssertEqual(LiveSigns.above([mark(100, 100), mark(100, 157)]), [true, false], "a dot under the label")
        XCTAssertEqual(LiveSigns.above([mark(100, 100), mark(100, 158)]), [false, false])
        XCTAssertEqual(LiveSigns.above([]), [])
    }

    func testWhereTheLabelStands() {
        let below = LiveSigns.label(of: mark(100, 200), above: false)
        XCTAssertEqual(below, CGRect(x: 50, y: 220, width: 100, height: 22))
        let above = LiveSigns.label(of: mark(100, 200), above: true)
        XCTAssertEqual(above, CGRect(x: 50, y: 158, width: 100, height: 22))
    }

    /// A finger beside a dot or on its label still means that person; of two, the nearer dot.
    func testWhoIsUnderTheFinger() {
        let marks = [mark(100, 100), mark(130, 100), mark(300, 300)]
        XCTAssertEqual(LiveSigns.hit(CGPoint(x: 112, y: 100), marks), 0)
        XCTAssertEqual(LiveSigns.hit(CGPoint(x: 118, y: 100), marks), 1)
        XCTAssertEqual(LiveSigns.hit(CGPoint(x: 300, y: 276), marks), 2)
        XCTAssertNil(LiveSigns.hit(CGPoint(x: 300, y: 275), marks))
        XCTAssertEqual(LiveSigns.hit(CGPoint(x: 345, y: 330), marks), 2, "on the label")
        XCTAssertNil(LiveSigns.hit(CGPoint(x: 355, y: 330), marks))
        XCTAssertNil(LiveSigns.hit(.zero, []))
    }

    func testAnOverlongNameIsCut() {
        XCTAssertEqual(LiveSigns.short("Kim"), "Kim")
        XCTAssertEqual(LiveSigns.short("Maximiliane Oberhuber-Moser"), "Maximiliane Oberhub…")
    }
}
