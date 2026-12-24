import Foundation

/// An in-memory stand-in for the core's messages, for UI tests and previews:
/// two contacts, `kim` and `sam`, and one conversation with `kim`, two calls in it; with
/// attachments also `lea` and what she sent, with live positions also their begins and
/// ends with `kim`. No server, no core; the same
/// every time, only the times follow the clock.
private final class FakeMessageStore: @unchecked Sendable {
    private let lock = NSLock()
    private var contacts = [
        MessageContact(id: "kim", name: "Kim", listed: true),
        MessageContact(id: "sam", name: "Sam", listed: true),
    ]
    /// Per peer, oldest first.
    private var messages: [String: [MessageInfo]]
    private var unread: [String: UInt32]
    private var next = 1
    /// The files of pictures, by the id of their message.
    private var pictures: [String: URL] = [:]
    /// Messages whose files were asked for, with the reads until they are here.
    private var arriving: [String: Int] = [:]
    /// Called on the main thread a moment after files were asked for, as a round of
    /// the synchronisation would.
    private let changed: @MainActor () -> Void

    init(now: Date, attachments: Bool, live: Bool, changed: @escaping @MainActor () -> Void) {
        self.changed = changed
        let ms = Int64(now.timeIntervalSince1970 * 1000)
        let minute: Int64 = 60_000
        let day = 24 * 60 * minute
        messages = [
            "kim": [
                MessageInfo(
                    id: "m1", fromMe: false, text: "Fährst du morgen mit auf den Berg?",
                    attachment: nil, sentAtMs: ms - day - 2 * 60 * minute, state: "sent", reason: "", filesWaiting: 0),
                MessageInfo(
                    id: "m2", fromMe: true, text: "Ja, gern. Um acht am Parkplatz?",
                    attachment: nil, sentAtMs: ms - day - 110 * minute, state: "sent", reason: "", filesWaiting: 0),
                MessageInfo(
                    id: "c1", fromMe: true, text: "", attachment: .call(outcome: "answered", durationS: 272),
                    sentAtMs: ms - 30 * minute, state: "sent", reason: "", filesWaiting: 0),
                MessageInfo(
                    id: "c2", fromMe: false, text: "", attachment: .call(outcome: "no_answer", durationS: nil),
                    sentAtMs: ms - 10 * minute, state: "sent", reason: "", filesWaiting: 0),
                MessageInfo(
                    id: "m3", fromMe: true, text: "Bin unterwegs.", attachment: nil,
                    sentAtMs: ms - 6 * minute, state: "failed", reason: "no_recipient", filesWaiting: 0),
                MessageInfo(
                    id: "m4", fromMe: false, text: "Bin am Parkplatz", attachment: nil,
                    sentAtMs: ms - 5 * minute, state: "sent", reason: "", filesWaiting: 0),
            ]
        ]
        unread = ["kim": 1]
        if attachments { addLea(ms - 60 * minute) }
        if live { addLive(ms) }
    }

    /// The own one ended, which the server did not take; Kim's runs.
    private func addLive(_ ms: Int64) {
        messages["kim"]?.append(
            MessageInfo(
                id: "v1", fromMe: true, text: "", attachment: .live(begins: false, untilMs: nil, running: false),
                sentAtMs: ms - 3 * 60_000, state: "failed", reason: "no_recipient", filesWaiting: 0))
        messages["kim"]?.append(
            MessageInfo(
                id: "v2", fromMe: false, text: "",
                attachment: .live(begins: true, untilMs: ms + 3_600_000, running: true), sentAtMs: ms - 2 * 60_000,
                state: "sent", reason: "", filesWaiting: 0))
    }

    /// Lea sent a picture, a place, a route that is not fetched, and a tour with
    /// three of its six photos and notes here.
    private func addLea(_ ms: Int64) {
        contacts.append(MessageContact(id: "lea", name: "Lea", listed: true))
        let carried: [AttachmentInfo] = [
            .image(width: 1200, height: 1600, file: "here"),
            .point(lat: FakeMessagePlaces.hut.lat, lon: FakeMessagePlaces.hut.lon, name: "Hütte", address: nil),
            .route(
                name: "Runde über den Sattel", profile: "hike", distanceM: 4_200, ascentM: 310, file: "not_fetched",
                taken: nil),
            .tour(
                name: "Risserkogel", activity: "hike", startedMs: ms - 86_400_000, distanceM: 12_400, ascentM: 980,
                photos: 4, notes: 2, parts: 6, partsHere: 3, missing: 0, canAdd: 0, file: "here", taken: nil),
        ]
        messages["lea"] = carried.enumerated().map { index, attachment in
            MessageInfo(
                id: "l\(index + 1)", fromMe: false, text: index == 0 ? "Blick vom Gipfel" : "", attachment: attachment,
                sentAtMs: ms + Int64(index) * 60_000, state: "sent", reason: "", filesWaiting: 0)
        }
        let picture = FileManager.default.temporaryDirectory.appendingPathComponent("message-fake.jpg")
        if (try? MediaFakes.jpeg().write(to: picture)) != nil { pictures["l1"] = picture }
    }

    func allContacts() -> [MessageContact] { contacts }

    func chats() -> [ChatInfo] {
        lock.withLock {
            messages.compactMap { peer, list -> ChatInfo? in
                guard let last = list.last else { return nil }
                let name = contacts.first { $0.id == peer }?.name ?? ""
                return ChatInfo(
                    peer: peer, name: name, lastText: last.text, lastAttachment: last.attachment.map(Self.kind),
                    lastAtMs: last.sentAtMs, lastFromMe: last.fromMe, unread: unread[peer] ?? 0)
            }
            .sorted { $0.lastAtMs > $1.lastAtMs }
        }
    }

    private static func kind(_ attachment: AttachmentInfo) -> String {
        switch attachment {
        case .image: return "image"
        case .point: return "point"
        case .route: return "route"
        case .tour: return "tour"
        case .live(let begins, _, _): return begins ? "live" : "live_end"
        case .call(let outcome, _):
            return ["no_answer", "cancelled", "busy"].contains(outcome) ? "call_missed" : "call"
        case .unknown: return "unknown"
        }
    }

    /// The messages as they are; own ones that wait are sent after this read. Files
    /// that were asked for are on their way in the first read and here in the second.
    func list(_ peer: String) -> [MessageInfo] {
        lock.withLock {
            for message in messages[peer] ?? [] {
                guard let reads = arriving[message.id] else { continue }
                arriving[message.id] = reads > 1 ? reads - 1 : nil
                if reads == 1 { change(message.id, Self.arrived) }
            }
            let list = messages[peer] ?? []
            messages[peer] = list.map { message in
                var message = message
                if message.state == "pending" {
                    message.state = "sent"
                    message.filesWaiting = 0
                }
                return message
            }
            return list
        }
    }

    /// Changes what the message `id` carries; with the lock held.
    private func change(_ id: String, _ work: (AttachmentInfo) -> AttachmentInfo) {
        for (peer, list) in messages {
            messages[peer] = list.map { message in
                guard message.id == id, let attachment = message.attachment else { return message }
                var message = message
                message.attachment = work(attachment)
                return message
            }
        }
    }

    private static func arrived(_ attachment: AttachmentInfo) -> AttachmentInfo {
        switch attachment {
        case .route(let name, let profile, let distance, let ascent, _, let taken):
            return .route(
                name: name, profile: profile, distanceM: distance, ascentM: ascent, file: "here", taken: taken)
        case .tour(
            let name, let activity, let started, let distance, let ascent, let photos, let notes, let parts, _,
            let missing, _, _, let taken):
            return .tour(
                name: name, activity: activity, startedMs: started, distanceM: distance, ascentM: ascent,
                photos: photos, notes: notes, parts: parts, partsHere: parts, missing: missing, canAdd: missing,
                file: "here", taken: taken)
        default:
            return attachment
        }
    }

    private static func loading(_ attachment: AttachmentInfo) -> AttachmentInfo {
        guard case .route(let name, let profile, let distance, let ascent, "not_fetched", let taken) = attachment
        else { return attachment }
        return .route(
            name: name, profile: profile, distanceM: distance, ascentM: ascent, file: "loading", taken: taken)
    }

    func send(_ peer: String, _ text: String) throws -> String {
        guard Self.textOk(text) else { throw CoreError.Failed(code: "message_text", message: "bad text") }
        return try lock.withLock {
            guard contacts.contains(where: { $0.id == peer && $0.listed }) else {
                throw CoreError.Failed(code: "no_such_contact", message: "no such contact")
            }
            let id = "f\(next)"
            next += 1
            let ms = Int64(Date().timeIntervalSince1970 * 1000)
            messages[peer, default: []].append(
                MessageInfo(
                    id: id, fromMe: true, text: text, attachment: nil, sentAtMs: ms, state: "pending", reason: "",
                    filesWaiting: 0))
            return id
        }
    }

    /// Sends what is given; a route or tour only under its kind, as nothing here knows its name.
    func attach(_ peer: String, _ attachment: MessageAttachment, _ text: String) throws {
        let carried: AttachmentInfo
        var picture: URL?
        switch attachment {
        case .picture(let url):
            let prepared = try PictureFile.prepare(url, full: false)
            picture = prepared.url
            carried = .image(width: prepared.width, height: prepared.height, file: "here")
        case .point(let point):
            carried = .point(lat: point.lat, lon: point.lon, name: point.name, address: point.address)
        case .route:
            carried = .route(name: "", profile: "hike", distanceM: 0, ascentM: nil, file: "here", taken: nil)
        case .tour:
            carried = .tour(
                name: nil, activity: "hike", startedMs: nil, distanceM: nil, ascentM: nil, photos: 0, notes: 0,
                parts: 0, partsHere: 0, missing: 0, canAdd: 0, file: "here", taken: nil)
        }
        try lock.withLock {
            guard contacts.contains(where: { $0.id == peer && $0.listed }) else {
                throw CoreError.Failed(code: "no_such_contact", message: "no such contact")
            }
            let id = "f\(next)"
            next += 1
            pictures[id] = picture
            messages[peer, default: []].append(
                MessageInfo(
                    id: id, fromMe: true, text: text, attachment: carried,
                    sentAtMs: Int64(Date().timeIntervalSince1970 * 1000), state: "pending", reason: "",
                    filesWaiting: picture == nil ? 0 : 1))
        }
    }

    func file(_ id: String) -> URL? {
        lock.withLock { pictures[id] }
    }

    func fetch(_ id: String) {
        lock.withLock {
            change(id, Self.loading)
            arriving[id] = 2
        }
        let changed = changed
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            MainActor.assumeIsolated { changed() }
        }
    }

    /// Only the conversation changes: no tour or route comes to be.
    func takeOver(_ id: String) -> TakenOverInfo {
        lock.withLock {
            var taken = TakenOverInfo(item: "fake-\(id)", kind: "route", added: 0, missing: 0, existed: false)
            change(id) { attachment in
                switch attachment {
                case .route(let name, let profile, let distance, let ascent, let file, let before):
                    taken.existed = before != nil
                    return .route(
                        name: name, profile: profile, distanceM: distance, ascentM: ascent, file: file,
                        taken: taken.item)
                case .tour(
                    let name, let activity, let started, let distance, let ascent, let photos, let notes,
                    let parts, let here, let missing, _, let file, let before):
                    taken.kind = "tour"
                    taken.existed = before != nil
                    taken.missing = parts - here
                    taken.added = before == nil ? here : missing - taken.missing
                    return .tour(
                        name: name, activity: activity, startedMs: started, distanceM: distance, ascentM: ascent,
                        photos: photos, notes: notes, parts: parts, partsHere: here, missing: taken.missing,
                        canAdd: 0, file: file, taken: taken.item)
                default:
                    return attachment
                }
            }
            return taken
        }
    }

    func markRead(_ peer: String) {
        lock.withLock { unread[peer] = 0 }
    }

    func delete(_ id: String) {
        lock.withLock {
            for (peer, list) in messages {
                let left = list.filter { $0.id != id }
                messages[peer] = left.isEmpty ? nil : left
            }
        }
    }

    func clear(_ peer: String) {
        lock.withLock {
            messages[peer] = nil
            unread[peer] = nil
        }
    }

    func retry(_ id: String) {
        lock.withLock {
            for (peer, list) in messages {
                messages[peer] = list.map { message in
                    guard message.id == id, message.state == "failed" else { return message }
                    var message = message
                    message.state = "pending"
                    message.reason = ""
                    return message
                }
            }
        }
    }

    func totalUnread() -> UInt32 {
        lock.withLock { unread.values.reduce(0, +) }
    }

    /// The fake's own stand-in for the core's check: at most 4000 characters, and not blank without an attachment.
    static func textOk(_ text: String, hasAttachment: Bool = false) -> Bool {
        (hasAttachment || !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) && text.count <= 4000
    }
}

/// Where Lea's things are: within the fixture region `mini`.
private enum FakeMessagePlaces {
    static let hut = LatLon(lat: 47.5753, lon: 11.5521)
    static let line = [hut, LatLon(lat: 47.5770, lon: 11.5545), LatLon(lat: 47.5788, lon: 11.5538)]

    static let tour = TourPreviewInfo(
        name: "Risserkogel", activity: "hike", segments: [line],
        media: [
            PreviewMediaInfo(id: "p1", kind: "photo", lat: line[1].lat, lon: line[1].lon),
            PreviewMediaInfo(id: "p2", kind: "text", lat: line[2].lat, lon: line[2].lon),
        ])

    static let route = PlanResult(
        request: PlanInput(
            waypoints: [line[0], line[2]], legs: [LegInput(profile: "hike", options: [])], stageEnds: []),
        legs: [
            PlanLeg(
                profile: "hike", color: "#2f855a", line: line, distanceM: 4_200, ascentM: 310, descentM: 40,
                timeS: 5_400, errorCode: nil, errorMessage: nil)
        ],
        elevation: [], stages: [],
        total: PlanTotals(
            distanceM: 4_200, ascentM: 310, descentM: 40, timeS: 5_400, minEleM: nil, maxEleM: nil, failedLegs: 0))
}

extension MessageCalls {
    /// Calls into a fresh in-memory store, signed in. `attachments`: with the second
    /// conversation, with `lea`; `live`: with live positions in the one with `kim`; `changed` is called when what was fetched may be read.
    static func fake(
        attachments: Bool = false, live: Bool = false, changed: @escaping @MainActor () -> Void = {}
    ) -> MessageCalls {
        let store = FakeMessageStore(now: Date(), attachments: attachments, live: live, changed: changed)
        return MessageCalls(
            signedIn: { true },
            contacts: { store.allContacts() },
            chats: { store.chats() },
            list: { store.list($0) },
            send: { try store.send($0, $1) },
            markRead: { store.markRead($0) },
            delete: { store.delete($0) },
            clear: { store.clear($0) },
            retry: { store.retry($0) },
            unread: { store.totalUnread() },
            attach: {
                try store.attach($0, $1, $2)
                return 0
            },
            file: { store.file($0) },
            fetch: { id, _ in store.fetch(id) },
            tour: { _ in FakeMessagePlaces.tour },
            route: { _ in FakeMessagePlaces.route },
            takeOver: { store.takeOver($0) },
            textOk: { FakeMessageStore.textOk($0, hasAttachment: $1) })
    }
}
