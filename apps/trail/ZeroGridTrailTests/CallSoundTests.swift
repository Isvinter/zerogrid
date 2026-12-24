import XCTest
@testable import ZeroGridTrail

@MainActor
final class CallSoundTests: XCTestCase {
    /// A connection that logs what is asked of it; each of its answers waits until the test gives it.
    private final class FakePeer: CallPeer {
        struct Failed: Error {}

        var onCandidate: ((_ sdp: String, _ mid: String?, _ index: Int32) -> Void)?
        var onState: ((CallPeerState) -> Void)?
        private(set) var asked: [String] = []
        private var waiting: [CheckedContinuation<String, Error>] = []

        func offer(restart: Bool) async throws -> String { try await wait("offer restart=\(restart)") }
        func answer(to sdp: String) async throws -> String { try await wait("answer \(sdp)") }
        func accept(answer sdp: String) async throws { _ = try await wait("accept \(sdp)") }
        func add(sdp: String, mid: String?, index: Int32) async throws {
            _ = try await wait("add \(sdp) \(mid ?? "-") \(index)")
        }
        func use(_ access: CallAccess) { asked.append("use \(access.username)") }
        func setMuted(_ on: Bool) { asked.append("muted=\(on)") }
        func close() { asked.append("close") }

        private func wait(_ what: String) async throws -> String {
            asked.append(what)
            return try await withCheckedThrowingContinuation { waiting.append($0) }
        }

        /// Lets the order that runs end; nil lets it fail.
        func finish(_ sdp: String? = "") async {
            guard !waiting.isEmpty else { return XCTFail("nothing runs") }
            let first = waiting.removeFirst()
            if let sdp { first.resume(returning: sdp) } else { first.resume(throwing: Failed()) }
            await CallSoundTests.settle()
        }
    }

    private var peers: [FakePeer] = []
    private var heard: [String] = []

    private func makeSound() -> OrderedSound {
        let sound = OrderedSound { _ in
            let peer = FakePeer()
            self.peers.append(peer)
            return peer
        }
        sound.onEvent = { call, event in self.heard.append("\(call) \(Self.name(event))") }
        return sound
    }

    private static func name(_ event: CallMediaEvent) -> String {
        switch event {
        case .offer(let sdp): return "offer \(sdp)"
        case .answer(let sdp): return "answer \(sdp)"
        case .candidate(let sdp, let mid, let index): return "candidate \(sdp) \(mid ?? "-") \(index)"
        case .connected: return "connected"
        case .disconnected: return "disconnected"
        case .failed: return "failed"
        }
    }

    private func access(_ name: String) -> CallAccess {
        CallAccess(urls: ["turn:relay.invalid"], username: name, credential: "secret")
    }

    /// Everything that can run by now has run.
    private static func settle() async {
        for _ in 0..<50 { await Task.yield() }
    }

    func testOrdersRunOneAfterTheOther() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: false), call: "1")
        sound.perform(.setOffer(sdp: "theirs"), call: "1")
        sound.perform(.addCandidate(sdp: "c1", mid: "0", index: 0), call: "1")
        sound.perform(.addCandidate(sdp: "c2", mid: nil, index: 1), call: "1")
        await Self.settle()
        XCTAssertEqual(peers[0].asked, ["muted=false", "answer theirs"])
        XCTAssertEqual(heard, [])

        await peers[0].finish("mine")
        XCTAssertEqual(heard, ["1 answer mine"])
        XCTAssertEqual(peers[0].asked.last, "add c1 0 0")
        await peers[0].finish()
        XCTAssertEqual(peers[0].asked.last, "add c2 - 1")
        await peers[0].finish()
        // The line starts again after it was empty.
        sound.perform(.setAnswer(sdp: "theirs"), call: "1")
        await Self.settle()
        XCTAssertEqual(peers[0].asked.last, "accept theirs")
        await peers[0].finish()
        XCTAssertEqual(heard, ["1 answer mine"])
    }

    func testCandidatesWaitForTheirOffer() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: true), call: "1")
        await Self.settle()
        XCTAssertEqual(peers[0].asked.last, "offer restart=false")
        peers[0].onCandidate?("c1", "0", 0)
        peers[0].onCandidate?("c2", nil, 1)
        XCTAssertEqual(heard, [])

        await peers[0].finish("mine")
        peers[0].onCandidate?("c3", "0", 0)
        XCTAssertEqual(
            heard, ["1 offer mine", "1 candidate c1 0 0", "1 candidate c2 - 1", "1 candidate c3 0 0"])
    }

    func testCandidatesWaitForTheirAnswer() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: false), call: "1")
        sound.perform(.setOffer(sdp: "theirs"), call: "1")
        await Self.settle()
        peers[0].onCandidate?("c1", "0", 0)
        // The state does not wait: it belongs to no description.
        peers[0].onState?(.connected)
        XCTAssertEqual(heard, ["1 connected"])

        await peers[0].finish("mine")
        XCTAssertEqual(heard, ["1 connected", "1 answer mine", "1 candidate c1 0 0"])
    }

    func testAFailedOfferSaysNothingAndGoesOn() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: true), call: "1")
        sound.perform(.restart(access: access("b")), call: "1")
        await Self.settle()
        peers[0].onCandidate?("lost", "0", 0)
        await peers[0].finish(nil)
        XCTAssertEqual(heard, [])
        XCTAssertEqual(peers[0].asked.last, "offer restart=true")

        peers[0].onCandidate?("c1", "0", 0)
        await peers[0].finish("second")
        XCTAssertEqual(heard, ["1 offer second", "1 candidate c1 0 0"])
    }

    func testRestartUsesTheNewAccessFirst() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: true), call: "1")
        await Self.settle()
        await peers[0].finish("first")
        sound.perform(.restart(access: access("b")), call: "1")
        await Self.settle()
        XCTAssertEqual(
            peers[0].asked, ["muted=false", "offer restart=false", "use b", "offer restart=true"])
        await peers[0].finish("second")
        XCTAssertEqual(heard, ["1 offer first", "1 offer second"])
    }

    func testRenewMakesNoOffer() async {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: false), call: "1")
        sound.perform(.renew(access: access("b")), call: "1")
        await Self.settle()
        XCTAssertEqual(peers[0].asked, ["muted=false", "use b"])
        XCTAssertEqual(heard, [])
    }

    func testNothingComesAfterClose() async throws {
        let sound = makeSound()
        sound.perform(.open(access: access("a"), offer: true), call: "1")
        sound.perform(.setAnswer(sdp: "theirs"), call: "1")
        await Self.settle()
        // WebRTC may have sent these on their way before it was closed.
        let candidate = try XCTUnwrap(peers[0].onCandidate)
        let state = try XCTUnwrap(peers[0].onState)
        sound.perform(.close, call: "1")
        XCTAssertEqual(peers[0].asked.last, "close")
        await peers[0].finish("late")
        candidate("c1", "0", 0)
        state(.failed)
        XCTAssertEqual(heard, [])
        XCTAssertEqual(peers[0].asked.last, "close", "the waiting order is dropped")

        // The same when another call takes the place, which need not wait for the old one.
        sound.perform(.open(access: access("a"), offer: true), call: "2")
        await Self.settle()
        sound.perform(.open(access: access("a"), offer: true), call: "3")
        await Self.settle()
        XCTAssertEqual(peers[1].asked.last, "close")
        XCTAssertEqual(peers[2].asked.last, "offer restart=false")
        await peers[1].finish("late")
        // Nor does an order for the old call reach the new one.
        sound.perform(.close, call: "2")
        sound.perform(.renew(access: access("b")), call: "2")
        await peers[2].finish("mine")
        XCTAssertEqual(heard, ["3 offer mine"])
        XCTAssertEqual(peers[2].asked, ["muted=false", "offer restart=false"])

        sound.close()
        XCTAssertEqual(peers[2].asked.last, "close")
    }

    func testMutedBeforeItOpens() async {
        let sound = makeSound()
        sound.setMuted(true)
        sound.perform(.open(access: access("a"), offer: false), call: "1")
        XCTAssertEqual(peers[0].asked, ["muted=true"])
        sound.setMuted(false)
        XCTAssertEqual(peers[0].asked, ["muted=true", "muted=false"])

        // It holds for the next call too.
        sound.setMuted(true)
        sound.perform(.open(access: access("a"), offer: false), call: "2")
        XCTAssertEqual(peers[1].asked, ["muted=true"])
    }
}
