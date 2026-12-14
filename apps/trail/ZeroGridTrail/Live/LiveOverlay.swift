import CoreLocation
import MapLibre
import SwiftUI
import UIKit

/// Those who send the live position on the map: a dot with the initial, and beside it the
/// name and how old the position is. Drawing only: the dots take no touches, so that the
/// map moves under a finger on one; who a tap means is asked here (`hit`).
@MainActor
final class LiveOverlay {
    private let mapView: MLNMapView
    private var people: [LivePositionInfo] = []
    /// One for each of `people`, in their order.
    private var dots: [LiveAnnotation] = []
    private var now = Date()

    /// Whose card shows.
    var chosen: String? {
        didSet { if chosen != oldValue { arrange() } }
    }

    init(mapView: MLNMapView) {
        self.mapView = mapView
    }

    /// Where people are, for the self-test.
    var coordinates: [CLLocationCoordinate2D] { people.map { Self.coordinate($0) } }

    static func coordinate(_ person: LivePositionInfo) -> CLLocationCoordinate2D {
        CLLocationCoordinate2D(latitude: person.lat, longitude: person.lon)
    }

    func show(_ people: [LivePositionInfo], now: Date) {
        self.people = people
        self.now = now
        let before = Dictionary(dots.map { ($0.user, $0) }, uniquingKeysWith: { first, _ in first })
        var fresh: [LiveAnnotation] = []
        dots = people.map { person in
            let at = Self.coordinate(person)
            if let dot = before[person.user] {
                if dot.coordinate.latitude != at.latitude || dot.coordinate.longitude != at.longitude {
                    dot.coordinate = at
                }
                return dot
            }
            let dot = LiveAnnotation()
            dot.user = person.user
            dot.coordinate = at
            fresh.append(dot)
            return dot
        }
        let kept = Set(people.map(\.user))
        let gone = before.values.filter { !kept.contains($0.user) }
        if !gone.isEmpty { mapView.removeAnnotations(Array(gone)) }
        // Before they are added: the map may ask for their views at once.
        arrange()
        if !fresh.isEmpty { mapView.addAnnotations(fresh) }
    }

    /// Says anew what the labels tell and on which side they stand; also while the map
    /// moves, which brings people closer together or apart.
    func arrange() {
        guard !people.isEmpty else { return }
        let above = LiveSigns.above(marks)
        for (index, person) in people.enumerated() {
            let sign = LiveSign(
                number: index + 1, name: MessageTexts.name(person.name), age: LiveTexts.age(person.atMs, now: now),
                stale: LiveTexts.stale(person.atMs, now: now), chosen: person.user == chosen, above: above[index])
            let dot = dots[index]
            guard dot.sign != sign else { continue }
            dot.sign = sign
            (mapView.view(for: dot) as? LivePersonView)?.show(sign)
        }
    }

    private var marks: [LiveMark] {
        people.map { person in
            LiveMark(
                at: mapView.convert(Self.coordinate(person), toPointTo: mapView),
                radius: person.user == chosen ? LiveSigns.chosenRadius : LiveSigns.radius,
                width: LivePersonView.labelWidth(
                    name: MessageTexts.name(person.name), age: LiveTexts.age(person.atMs, now: now)))
        }
    }

    /// The person a tap at this place means.
    func hit(at place: CLLocationCoordinate2D) -> LivePositionInfo? {
        hit(mapView.convert(place, toPointTo: mapView))
    }

    /// The person at this point of the map view.
    func hit(_ point: CGPoint) -> LivePositionInfo? {
        LiveSigns.hit(point, marks).map { people[$0] }
    }

    /// The view of one of the overlay's annotations; nil for any other.
    func view(for annotation: MLNAnnotation) -> MLNAnnotationView? {
        guard let dot = annotation as? LiveAnnotation else { return nil }
        let reused = mapView.dequeueReusableAnnotationView(withIdentifier: LivePersonView.reuseIdentifier)
        let view = reused as? LivePersonView ?? LivePersonView(reuseIdentifier: LivePersonView.reuseIdentifier)
        if let sign = dot.sign { view.show(sign) }
        return view
    }
}

/// What the view of a person shows.
struct LiveSign: Equatable {
    /// Among those on the map, from 1, for the tests.
    let number: Int
    let name: String
    let age: String
    let stale: Bool
    let chosen: Bool
    /// The label stands above the dot.
    let above: Bool
}

final class LiveAnnotation: MLNPointAnnotation {
    var user = ""
    var sign: LiveSign?
}

/// The dot with the initial and the label with name and age; an old position is pale.
final class LivePersonView: MLNAnnotationView {
    static let reuseIdentifier = "live-person"
    private static let nameFont = UIFont.systemFont(ofSize: 12, weight: .semibold)
    private static let ageFont = UIFont.monospacedDigitSystemFont(ofSize: 12, weight: .regular)
    private static let labelPadding: CGFloat = 8

    private let disc = UIView()
    private let letter = UILabel()
    private let bubble = UIView()
    private let label = UILabel()
    private var sign: LiveSign?

    override init(reuseIdentifier: String?) {
        super.init(reuseIdentifier: reuseIdentifier)
        let side = 2 * LiveSigns.chosenRadius
        frame = CGRect(x: 0, y: 0, width: side, height: side)
        disc.layer.shadowColor = UIColor.black.cgColor
        disc.layer.shadowRadius = 1.5
        disc.layer.shadowOffset = CGSize(width: 0, height: 1)
        letter.textAlignment = .center
        disc.addSubview(letter)
        bubble.layer.cornerRadius = LiveSigns.labelHeight / 2
        bubble.layer.borderWidth = 1
        label.textAlignment = .center
        bubble.addSubview(label)
        // The label lies beside the bounds, so that only the dot takes the room of the view.
        addSubview(bubble)
        addSubview(disc)
        // A finger here moves and taps the map; MapLibre does not choose the dot either.
        isUserInteractionEnabled = false
        isEnabled = false
        isAccessibilityElement = true
        accessibilityTraits = .button
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    /// How wide the label of this person is.
    static func labelWidth(name: String, age: String) -> CGFloat {
        let text = words(name: name, age: age, nameColour: .black, ageColour: .black)
        return text.size().width.rounded(.up) + 2 * labelPadding
    }

    private static func words(
        name: String, age: String, nameColour: UIColor, ageColour: UIColor
    ) -> NSAttributedString {
        let text = NSMutableAttributedString(
            string: LiveSigns.short(name), attributes: [.font: nameFont, .foregroundColor: nameColour])
        text.append(
            NSAttributedString(string: " · \(age)", attributes: [.font: ageFont, .foregroundColor: ageColour]))
        return text
    }

    func show(_ sign: LiveSign) {
        self.sign = sign
        let radius = sign.chosen ? LiveSigns.chosenRadius : LiveSigns.radius
        let middle = CGPoint(x: bounds.midX, y: bounds.midY)
        disc.frame = CGRect(x: middle.x - radius, y: middle.y - radius, width: 2 * radius, height: 2 * radius)
        disc.layer.cornerRadius = radius
        disc.layer.borderWidth = sign.chosen ? 3 : 2
        disc.layer.shadowOpacity = sign.stale ? 0 : 0.35
        letter.frame = disc.bounds
        letter.font = .systemFont(ofSize: sign.chosen ? 18 : 15, weight: .bold)
        letter.text = String(sign.name.prefix(1)).uppercased()
        let width = Self.labelWidth(name: sign.name, age: sign.age)
        bubble.frame = LiveSigns.label(of: LiveMark(at: middle, radius: radius, width: width), above: sign.above)
        label.frame = bubble.bounds
        // The one whose card shows lies over the others.
        layer.zPosition = sign.chosen ? 1 : 0
        accessibilityIdentifier = "live-dot-\(sign.number)"
        accessibilityLabel = "\(sign.name), \(sign.age)"
        applyColours()
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        applyColours()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        applyColours()
    }

    /// The colours of the light or the dark look, as the map is shown.
    private func applyColours() {
        guard let sign else { return }
        let colour = { [traitCollection] (colour: Color) in UIColor(colour).resolvedColor(with: traitCollection) }
        let text = colour(ZG.Color.text)
        let muted = colour(ZG.Color.muted)
        let surface = colour(ZG.Color.surface)
        disc.backgroundColor = sign.stale ? surface : text
        disc.layer.borderColor = (sign.stale ? muted : surface).cgColor
        letter.textColor = sign.stale ? muted : surface
        bubble.backgroundColor = surface
        bubble.layer.borderColor = colour(ZG.Color.line).cgColor
        label.attributedText = Self.words(
            name: sign.name, age: sign.age, nameColour: sign.stale ? muted : text, ageColour: muted)
    }
}
