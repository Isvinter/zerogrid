import Foundation

// The decisions behind the views of attachments, apart from them so that they can be
// tested: the buttons of a card, the box of a picture, the pictures to be sent, the
// name of a chosen point, and which page stands over the conversation.

/// A sign in front of words about an attachment.
enum AttachmentMark {
    case clock, spinner, alert, check
}

/// What the card of a point, a route, a tour or something newer shows. Where a file is
/// and what was taken over comes from the core.
struct AttachmentCard {
    enum Action {
        case look, routeHere, take, reveal, load

        /// The name of the button in the `number`-th message, for the tests.
        func identifier(_ number: Int) -> String {
            switch self {
            case .look: return "message-look-\(number)"
            case .routeHere: return "message-route-here-\(number)"
            case .take: return "message-take-\(number)"
            case .reveal: return "message-reveal-\(number)"
            case .load: return "message-load-\(number)"
            }
        }
    }

    struct Button {
        let action: Action
        let title: String
        var enabled = true
    }

    struct State {
        let text: String
        let mark: AttachmentMark?
    }

    let title: String
    let facts: String
    private(set) var states: [State] = []
    private(set) var buttons: [Button] = []

    /// Nil for text alone, for a picture, and for a live position and a call, which are
    /// lines of their own.
    /// `wished`: it was asked for and waits for its file. `waitsForWifi`: photos and notes are
    /// not fetched over this network.
    init?(_ message: MessageInfo, wished: Bool, waitsForWifi: Bool) {
        guard let attachment = message.attachment else { return nil }
        title = MessageTexts.title(attachment)
        facts = MessageTexts.facts(attachment)
        switch attachment {
        case .image, .live, .call:
            return nil
        case .unknown:
            break
        case .point:
            buttons = [Button(action: .look, title: MessageTexts.showPoint), Self.routeHere]
        case .route(_, _, _, _, let file, let taken):
            if taken == nil {
                offer(file, fromMe: message.fromMe, wished: wished)
            } else {
                tookOver(missing: 0, canAdd: 0)
            }
        case .tour(_, _, _, _, _, _, _, let parts, let here, let missing, let canAdd, let file, let taken):
            if taken == nil {
                offer(file, fromMe: message.fromMe, wished: wished)
            } else {
                tookOver(missing: missing, canAdd: canAdd)
            }
            // What is not at the server yet cannot be fetched either.
            if !message.fromMe && file != "waiting" {
                addParts(here: here, parts: parts, waitsForWifi: waitsForWifi)
            }
        }
    }

    /// The buttons in rows of two: more do not fit beside each other.
    var rows: [[Button]] {
        stride(from: 0, to: buttons.count, by: 2).map { Array(buttons[$0..<min($0 + 2, buttons.count)]) }
    }

    /// The button below the map on which `message` is looked at; nil if there is none.
    static func mapButton(_ message: MessageInfo) -> Button? {
        switch message.attachment {
        case .point: return routeHere
        case .route(_, _, _, _, _, let taken): return message.fromMe ? nil : takeOrReveal(taken)
        case .tour(_, _, _, _, _, _, _, _, _, _, _, _, let taken): return message.fromMe ? nil : takeOrReveal(taken)
        case .image, .live, .call, .unknown, nil: return nil
        }
    }

    private static let routeHere = Button(action: .routeHere, title: MessageTexts.routeHere)
    private static let reveal = Button(action: .reveal, title: MessageTexts.reveal)

    private static func takeOrReveal(_ taken: String?) -> Button {
        taken == nil ? Button(action: .take, title: MessageTexts.take) : reveal
    }

    /// Not taken over: to be looked at, and what others sent to be taken over.
    private mutating func offer(_ file: String, fromMe: Bool, wished: Bool) {
        // Asked for a moment ago: the core says so at the next reading.
        let shown = wished && ["not_fetched", "failed"].contains(file) ? "loading" : file
        if let text = MessageTexts.fileState(shown, image: false) {
            states.append(State(text: text, mark: Self.mark(shown)))
        }
        let enabled = file != "waiting" && !(file == "failed" && fromMe)
        buttons.append(Button(action: .look, title: MessageTexts.look, enabled: enabled))
        if !fromMe { buttons.append(Button(action: .take, title: MessageTexts.take, enabled: enabled)) }
    }

    private mutating func tookOver(missing: UInt32, canAdd: UInt32) {
        states.append(State(text: MessageTexts.takenState(missing: missing), mark: .check))
        buttons.append(Self.reveal)
        if canAdd > 0 { buttons.append(Button(action: .take, title: MessageTexts.takeMore)) }
    }

    private mutating func addParts(here: UInt32, parts: UInt32, waitsForWifi: Bool) {
        guard let text = MessageTexts.partsState(here: here, parts: parts, waitsForWifi: waitsForWifi) else { return }
        states.append(State(text: text, mark: nil))
        if waitsForWifi { buttons.append(Button(action: .load, title: MessageTexts.loadNow)) }
    }

    static func mark(_ file: String) -> AttachmentMark? {
        switch file {
        case "waiting": return .clock
        case "loading": return .spinner
        case "failed": return .alert
        default: return nil
        }
    }
}

/// A way out of the message pages; it is gone once they closed.
enum MessagesExit: Equatable {
    /// The account page of the settings.
    case account
    /// The own tour or route with this id.
    case tour(String)
    case route(String)
    /// A place on the map.
    case place(LatLon)
    /// The account with this id, where it sends its live position from.
    case person(String)

    /// Where a button of an attachment leads; nil if it stays in the conversation.
    init?(_ action: AttachmentCard.Action, of message: MessageInfo) {
        switch (action, message.attachment) {
        case (.routeHere, .point(let lat, let lon, _, _)?):
            self = .place(LatLon(lat: lat, lon: lon))
        case (.reveal, .route(_, _, _, _, _, let taken?)?):
            self = .route(taken)
        case (.reveal, .tour(_, _, _, _, _, _, _, _, _, _, _, _, let taken?)?):
            self = .tour(taken)
        default:
            return nil
        }
    }
}

// MARK: - Pictures

/// The box of a picture in a conversation: its size stands before the picture is there.
struct PictureBox {
    let size: CGSize
    /// The picture itself stands in the box.
    let shows: Bool
    /// What is said instead of the picture.
    let words: String?
    let mark: AttachmentMark?
    /// "Laden" is offered.
    let offers: Bool
    /// The box is too small for the words and a button that can be hit: it shows only
    /// the sign and, where loading is offered, is the button itself.
    let signOnly: Bool

    private static let touch: CGFloat = 44

    /// `unreadable`: the file is here, but there is no picture in it.
    init(width: UInt32, height: UInt32, file: String, fromMe: Bool, unreadable: Bool) {
        let box = MessageTexts.imageBox(width: width, height: height)
        size = CGSize(width: max(Self.touch, box.width), height: max(Self.touch, box.height))
        shows = file == "here" && !unreadable
        let shown = unreadable ? "failed" : file
        words = MessageTexts.fileState(shown, image: true)
        mark = AttachmentCard.mark(shown)
        // One's own that failed is gone, and one that cannot be read would come as it is.
        offers = file == "not_fetched" || (file == "failed" && !fromMe)
        signOnly = offers ? size.width < 150 || size.height < 140 : size.width < 120 || size.height < 80
    }
}

/// Names a small picture in memory: the path, which holds the account and the content's
/// name, and the size and time of the file, so that a changed one is not shown as it was.
enum PictureKey {
    static func of(_ url: URL) -> String? {
        guard let found = try? FileManager.default.attributesOfItem(atPath: url.path) else { return nil }
        let size = (found[.size] as? NSNumber)?.int64Value ?? 0
        let changed = (found[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        return "\(url.path)|\(size)|\(changed)"
    }
}

/// The pictures on the page that confirms them: at most ten, each can be taken out.
struct PictureBatch {
    static let most = 10

    private(set) var pictures: [URL]
    /// Chosen beyond the first ten.
    let surplus: [URL]
    /// None was taken out or sent yet.
    private var whole = true

    init(_ files: [URL]) {
        pictures = Array(files.prefix(Self.most))
        surplus = Array(files.dropFirst(Self.most))
    }

    /// That more were chosen than go along.
    var notice: String? { whole && !surplus.isEmpty ? MessageTexts.firstTen : nil }

    var attachments: [MessageAttachment] { pictures.map { .picture($0) } }

    mutating func remove(_ picture: URL) {
        pictures.removeAll { $0 == picture }
        whole = false
    }

    /// Keeps what was not sent; the others are returned, whose files can go.
    mutating func keep(_ notSent: [MessageAttachment]) -> [URL] {
        let sent = pictures.filter { !notSent.contains(.picture($0)) }
        pictures.removeAll { sent.contains($0) }
        if !sent.isEmpty { whole = false }
        return sent
    }
}

// MARK: - A point

/// The point being chosen under the pin: whether the own position is still looked for,
/// and what the point is called.
struct PointChoice: Equatable {
    enum Place {
        /// "Mein Standort": the map goes to the own position.
        case here
        /// "Punkt von der Karte".
        case map
    }

    /// Nearer than this the pin still stands at the own position.
    private static let nearMetres = 10.0
    /// An older position is not where one is.
    private static let maxAgeS = 60.0
    /// The core takes a name of at most this many characters.
    private static let nameMax = 200

    let place: Place
    /// The own position is looked for.
    private(set) var searching: Bool
    private var found = false
    /// The pin stands at the own position.
    private var atOwn = false
    private var dragged = false
    private var typed: String?

    init(_ place: Place) {
        self.place = place
        searching = place == .here
    }

    /// The own position was looked for and is not known.
    var unknown: Bool { place == .here && !searching && !found }

    var title: String { place == .here ? MessageTexts.plusHere : MessageTexts.plusPoint }

    /// What stands in the field: as typed, else by where the pin stands.
    var name: String { typed ?? preset }

    var sentName: String {
        let name = (typed ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        var cut = String.UnicodeScalarView()
        cut.append(contentsOf: name.unicodeScalars.prefix(Self.nameMax))
        return name.isEmpty ? preset : String(cut)
    }

    private var preset: String {
        place == .here && found && atOwn ? MessageTexts.plusHere : MessageTexts.unnamedPoint
    }

    /// The own position came, `ageS` seconds old; true: the map goes there. That is once,
    /// and never after the user moved the map.
    mutating func located(ageS: Double) -> Bool {
        guard place == .here, !found, ageS <= Self.maxAgeS else { return false }
        found = true
        searching = false
        atOwn = !dragged
        return !dragged
    }

    /// No position came in time. One that comes later still counts.
    mutating func gaveUp() {
        searching = false
    }

    /// The user moved the map.
    mutating func drag() {
        dragged = true
    }

    /// The pin stands this far from the own position.
    mutating func pin(metresFromOwn: Double) {
        atOwn = metresFromOwn <= Self.nearMetres
    }

    /// The field hands over its text also when nothing was typed.
    mutating func type(_ text: String) {
        if text != name { typed = text }
    }
}

// MARK: - A tour or a route

/// An own tour or route in the list to choose from.
struct MessageChoice: Identifiable, Equatable {
    let id: String
    let title: String
    let facts: String

    /// Those with every word of `search` in the title or the facts, whatever the case.
    static func found(_ all: [MessageChoice], _ search: String) -> [MessageChoice] {
        let words = search.lowercased().split(whereSeparator: \.isWhitespace)
        return all.filter { choice in
            let text = "\(choice.title) \(choice.facts)".lowercased()
            return words.allSatisfy { text.contains($0) }
        }
    }
}

extension MessageChoice {
    init(_ track: TrackSummary, calendar: Calendar = .current) {
        let sent = AttachmentInfo.tour(
            name: track.name, activity: track.activity, startedMs: nil, distanceM: track.distanceM, ascentM: nil,
            photos: 0, notes: 0, parts: 0, partsHere: 0, missing: 0, canAdd: 0, file: "here", taken: nil)
        let day = MessageTexts.date(track.startedMs, calendar: calendar)
        self.init(id: track.id, title: MessageTexts.title(sent), facts: "\(day) · \(MessageTexts.facts(sent))")
    }

    init(_ route: SavedRoute) {
        let sent = AttachmentInfo.route(
            name: route.name, profile: route.profile, distanceM: route.distanceM, ascentM: route.ascentM,
            file: "here", taken: nil)
        self.init(id: route.id, title: MessageTexts.title(sent), facts: MessageTexts.facts(sent))
    }
}

/// What "Tour …" and "Route …" let one choose.
enum ChoiceKind {
    case tour, route

    func title(to name: String) -> String {
        self == .tour ? MessageTexts.sendTour(to: name) : MessageTexts.sendRoute(to: name)
    }

    var search: String { self == .tour ? MessageTexts.searchTour : MessageTexts.searchRoute }

    /// Why the list is empty; `all`: how many there are without the search.
    func emptyText(all: Int) -> String {
        if all > 0 { return MessageTexts.noMatch }
        return self == .tour ? MessageTexts.noTours : MessageTexts.noRoutes
    }

    func attachment(_ id: String, withMedia: Bool) -> MessageAttachment {
        self == .tour ? .tour(id, withMedia: withMedia) : .route(id)
    }
}

// MARK: - "Senden an …"

/// What is sent from where it stands in the app, named as its message will show it.
extension SendWhat {
    /// `title`: what the tour is called here, also without a name.
    init(_ track: TrackView, title: String) {
        let summary = track.summary
        let photos = track.media.filter { $0.kind == "photo" }.count
        let sent = AttachmentInfo.tour(
            name: summary.name, activity: summary.activity, startedMs: summary.startedMs,
            distanceM: summary.distanceM, ascentM: summary.ascentM, photos: UInt32(photos),
            notes: UInt32(track.media.count - photos), parts: 0, partsHere: 0, missing: 0, canAdd: 0, file: "here",
            taken: nil)
        self.init(
            attachment: .tour(summary.id, withMedia: true), title: title, facts: MessageTexts.facts(sent))
    }

    /// The route as it is saved, not as it is planned at the moment.
    init(_ route: SavedRoute) {
        let choice = MessageChoice(route)
        self.init(attachment: .route(route.id), title: choice.title, facts: choice.facts)
    }

    /// A search hit with its name and town, or any place on the map.
    init(lat: Double, lon: Double, name: String = MessageTexts.unnamedPoint, town: String? = nil) {
        let point = PointInput(lat: lat, lon: lon, name: name, address: town == name ? nil : town)
        let sent = AttachmentInfo.point(lat: lat, lon: lon, name: point.name, address: point.address)
        self.init(attachment: .point(point), title: MessageTexts.title(sent), facts: MessageTexts.facts(sent))
    }

    init(photo: URL, timeMs: Int64?, calendar: Calendar = .current) {
        self.init(
            attachment: .picture(photo), title: MessageTexts.image,
            facts: timeMs.map { MessageTexts.date($0, calendar: calendar) } ?? "")
    }
}

// MARK: - The pages over a conversation

enum ChatOver: Identifiable {
    case camera
    /// With its number, see `ChatOverlay.openPicker`.
    case picker(Int)
    case pictures(PictureBatch)
    case point(PointChoice.Place)
    case choice(ChoiceKind, [MessageChoice])
    /// Starts the own live position.
    case live
    /// The picture of a message, large.
    case image(MessageInfo)
    case look(MessageLook)

    var id: String {
        switch self {
        case .camera: return "camera"
        case .picker: return "picker"
        case .pictures: return "pictures"
        case .point: return "point"
        case .choice: return "choice"
        case .live: return "live"
        case .image: return "image"
        case .look: return "look"
        }
    }

    /// A picture or a place of a message only shows; all else is being chosen, taken or sent.
    var onlyShows: Bool {
        switch self {
        case .image, .look: return true
        case .camera, .picker, .pictures, .point, .choice, .live: return false
        }
    }

    /// Over the whole screen; on a sheet, dragging the map would close it.
    var coversScreen: Bool {
        switch self {
        case .camera, .point, .image, .look: return true
        case .picker, .pictures, .choice, .live: return false
        }
    }
}

/// Which page stands over the conversation: one at a time, the next only once the one
/// before has slid away.
struct ChatOverlay {
    private(set) var current: ChatOver?
    private var next: ChatOver?
    private var leaving = false
    /// How many pickers were opened.
    private var pickers = 0

    /// Nothing stands there or slides away.
    var idle: Bool { current == nil && !leaving }

    /// A tapped notice must wait: a page with input stands or is about to, or one
    /// slides away, maybe with the next waiting for it (the pictures the camera took).
    var holdsTap: Bool { leaving || current.map { !$0.onlyShows } ?? false }

    mutating func open(_ page: ChatOver) {
        if idle {
            current = page
        } else {
            close()
            next = page
        }
    }

    /// Every picker has a number, to tell its pictures from those of an earlier one,
    /// which may still be copied while it is gone.
    mutating func openPicker() {
        pickers += 1
        open(.picker(pickers))
    }

    /// The picker with this number is in front.
    func shows(picker: Int) -> Bool {
        guard case .picker(let number)? = current else { return false }
        return number == picker
    }

    mutating func close() {
        guard current != nil else { return }
        current = nil
        leaving = true
    }

    /// The page has slid away.
    mutating func dismissed() {
        leaving = false
        current = next
        next = nil
    }
}

// MARK: - The map

/// How much of the edges of a map its panels take, in points.
struct MapMargins {
    var top: CGFloat
    var left: CGFloat
    var bottom: CGFloat
    var right: CGFloat

    /// The width of the panels on a low screen (an iPhone on its side): there they stand at
    /// the left, so that the middle of the map with the pin stays free.
    static let lowPanelWidth: CGFloat = 320

    /// Where in a view of `size` the middle of the map must go, so that what stands in
    /// the middle comes to the middle of the free part.
    func centre(of size: CGSize) -> CGPoint {
        CGPoint(x: (size.width - left + right) / 2, y: (size.height - top + bottom) / 2)
    }

    /// What is shown keeps clear of the panels; `safe`: the safe area, `bar`: how much the bar
    /// of the live position takes under the title; on a low screen it stands beside the map.
    static func clear(of safe: MapMargins, low: Bool, bar: CGFloat = 0) -> MapMargins {
        if low {
            return MapMargins(
                top: safe.top + 30, left: safe.left + lowPanelWidth + 40, bottom: safe.bottom + 30,
                right: safe.right + 30)
        }
        return MapMargins(
            top: safe.top + 180 + bar, left: safe.left + 40, bottom: safe.bottom + 110, right: safe.right + 40)
    }
}

/// The area around places, for a map that shows them all.
struct MapArea: Equatable {
    /// About 400 m: places closer together do not bring the map nearer than this.
    private static let least = 0.004

    let south: Double
    let west: Double
    let north: Double
    let east: Double

    /// Nil without places.
    init?(around places: [LatLon]) {
        guard let first = places.first else { return nil }
        var (south, north, west, east) = (first.lat, first.lat, first.lon, first.lon)
        for place in places {
            south = min(south, place.lat)
            north = max(north, place.lat)
            west = min(west, place.lon)
            east = max(east, place.lon)
        }
        let heighten = max(0, Self.least - (north - south)) / 2
        let widen = max(0, Self.least - (east - west)) / 2
        self.south = south - heighten
        self.north = north + heighten
        self.west = west - widen
        self.east = east + widen
    }

    /// A tour: its line decides what is seen, so that a photo taken far away does not shrink
    /// it to a speck. Only without a line do its photos and notes decide.
    init?(line: [LatLon], dots: [LatLon]) {
        self.init(around: line.isEmpty ? dots : line)
    }
}
