import Combine
import CoreLocation
import MapLibre
import SwiftUI
import UIKit

/// What the map over a conversation is for.
enum MessageMapMode {
    /// Looking at a point, a route or a tour.
    case look(MessageLook)
    /// Choosing the point to send, under the pin.
    case choose(PointChoice.Place)
}

/// The map over a conversation: one of its own, in the style of the map of the app. It
/// draws what is looked at, or knows what stands under its pin.
@MainActor
final class MessageMap: NSObject, ObservableObject, @preconcurrency MLNMapViewDelegate {
    let mapView: MLNMapView
    /// The map and over its middle, while a point is chosen, the pin.
    let view: MessageMapContainer
    /// The point being chosen; unused while looking.
    @Published private(set) var choice: PointChoice
    /// The map could not be loaded.
    @Published private(set) var message: String?

    private let main: MapController
    private let location: LocationService
    private let route: RouteOverlay
    private let choosing: Bool
    /// The photos and notes of a tour.
    private var dots: [LatLon] = []
    /// What is to be seen, as a whole.
    private var area: MapArea?
    /// How much the bar of the live position takes, with the space below it; 0 without it.
    private var bar: CGFloat = 0
    /// The user moved the map: it is not fitted any more.
    private var moved = false
    /// The own position the map went to.
    private var own: CLLocation?
    private var waiting: Task<Void, Never>?
    private var watches: Set<AnyCancellable> = []

    private static let dotsSource = "message-dots"
    /// How long a position is waited for.
    private static let waitS: UInt64 = 15

    init(main: MapController, mode: MessageMapMode) {
        self.main = main
        location = main.location
        mapView = MLNMapView(frame: .zero)
        route = RouteOverlay(mapView: mapView)
        switch mode {
        case .look:
            choosing = false
            choice = PointChoice(.map)
        case .choose(let place):
            choosing = true
            choice = PointChoice(place)
        }
        view = MessageMapContainer(mapView: mapView, pinned: choosing)
        super.init()
        route.dark = main.dark
        mapView.maximumZoomLevel = 19
        // The middle of the view is the middle of the map: the pin stands there.
        mapView.automaticallyAdjustsContentInset = false
        mapView.delegate = self
        mapView.setCenter(main.mapView.centerCoordinate, zoomLevel: main.mapView.zoomLevel, animated: false)
        mapView.locationManager = MapLocationManager(service: location)
        // The own position as a dot while the GPS runs for anyone.
        location.$running.removeDuplicates().sink { [weak self] running in
            guard let self else { return }
            // The position found stays, also once the GPS is not needed any more.
            self.mapView.showsUserLocation = running || self.own != nil
        }.store(in: &watches)
        if case .look(let look) = mode { draw(look) }
        // A tap chooses that place: the map glides it under the pin, as if moved by hand.
        if choosing {
            route.onTap = { [weak self] coordinate in
                guard let self else { return }
                self.moved = true
                self.choice.drag()
                self.mapView.setCenter(coordinate, animated: true)
            }
        }
        view.onLayout = { [weak self] in self?.fit() }
        do {
            mapView.styleURL = try main.styleURL()
        } catch {
            message = "Die Karte konnte nicht geladen werden: \(describe(error))"
        }
    }

    // MARK: Looking

    private func draw(_ look: MessageLook) {
        var places: [LatLon] = []
        switch look.content {
        case .point:
            guard case .point(let lat, let lon, _, _)? = look.message.attachment else { break }
            places = [LatLon(lat: lat, lon: lon)]
            let pin = MLNPointAnnotation()
            pin.coordinate = CLLocationCoordinate2D(latitude: lat, longitude: lon)
            mapView.addAnnotation(pin)
        case .route(let plan):
            route.show(RouteOverlay.Leg.all(of: plan))
            places = plan.request.waypoints + plan.legs.flatMap(\.line)
        case .tour(let tour):
            // The colour of a recorded tour on the map of the app.
            route.show(tour.segments.map { segment in
                RouteOverlay.Leg(
                    line: segment.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon) },
                    color: "#733bd9", failed: false)
            })
            dots = tour.media.compactMap { media in
                guard let lat = media.lat, let lon = media.lon else { return nil }
                return LatLon(lat: lat, lon: lon)
            }
            area = MapArea(line: tour.segments.flatMap { $0 }, dots: dots)
            return
        }
        area = MapArea(around: places)
    }

    /// The bar of the live position came, went or changed its height.
    func setBar(_ height: CGFloat) {
        let room = height > 0 ? height + ZG.Space.s2 : 0
        guard room != bar else { return }
        bar = room
        fit()
    }

    /// Shows all of it clear of the panels, again when the iPhone was turned, until the
    /// user moves the map.
    private func fit() {
        guard !moved, let area, view.bounds.width > 0, view.bounds.height > 0 else { return }
        let safe = view.safeAreaInsets
        let margins = MapMargins.clear(
            of: MapMargins(top: safe.top, left: safe.left, bottom: safe.bottom, right: safe.right),
            low: view.traitCollection.verticalSizeClass == .compact, bar: bar)
        let bounds = MLNCoordinateBounds(
            sw: CLLocationCoordinate2D(latitude: area.south, longitude: area.west),
            ne: CLLocationCoordinate2D(latitude: area.north, longitude: area.east))
        let camera = mapView.cameraThatFitsCoordinateBounds(
            bounds,
            edgePadding: UIEdgeInsets(
                top: margins.top, left: margins.left, bottom: margins.bottom, right: margins.right))
        // The camera only leaves room for the margins; the middle has to move by itself.
        // As edge padding of the camera they would stay on the map.
        mapView.setCamera(camera, animated: false)
        let centre = mapView.convert(margins.centre(of: view.bounds.size), toCoordinateFrom: mapView)
        mapView.setCenter(centre, zoomLevel: mapView.zoomLevel, animated: false)
    }

    // MARK: Choosing

    /// The page shows: "Mein Standort" looks for the own position.
    func start() {
        guard choice.searching, watches.count < 2 else { return }
        location.$last.sink { [weak self] last in
            if let last { self?.located(last) }
        }.store(in: &watches)
        location.$authorization.removeDuplicates().sink { [weak self] status in
            self?.authorized(status)
        }.store(in: &watches)
        location.require(.place)
    }

    /// The page went, whichever way.
    func stop() {
        waiting?.cancel()
        waiting = nil
        watches = []
        mapView.showsUserLocation = false
        location.release(.place)
    }

    /// The wait begins once iOS may tell the position, not while it still asks the user.
    private func authorized(_ status: CLAuthorizationStatus) {
        switch status {
        case .notDetermined:
            break
        case .authorizedWhenInUse, .authorizedAlways:
            guard waiting == nil else { return }
            waiting = Task { [weak self] in
                try? await Task.sleep(nanoseconds: Self.waitS * 1_000_000_000)
                guard !Task.isCancelled else { return }
                self?.choice.gaveUp()
            }
        default:
            choice.gaveUp()
        }
    }

    private func located(_ position: CLLocation) {
        guard own == nil else { return }
        let goes = choice.located(ageS: -position.timestamp.timeIntervalSinceNow)
        // Too old: the next one may do.
        guard !choice.searching, !choice.unknown else { return }
        own = position
        if goes {
            mapView.setCenter(position.coordinate, zoomLevel: max(mapView.zoomLevel, 15), animated: false)
        }
        // One is enough: a rest of the recording may save battery again. Published before
        // the value changes: released at once, the service would keep it as its last one.
        DispatchQueue.main.async { [weak self] in self?.location.release(.place) }
    }

    func type(_ name: String) {
        choice.type(name)
    }

    /// What stands under the pin, with its name.
    var point: PointInput {
        let at = under
        return PointInput(lat: at.latitude, lon: at.longitude, name: choice.sentName, address: nil)
    }

    private var under: CLLocationCoordinate2D {
        mapView.convert(CGPoint(x: mapView.bounds.midX, y: mapView.bounds.midY), toCoordinateFrom: mapView)
    }

    // MARK: MLNMapViewDelegate

    func mapView(_ mapView: MLNMapView, didFinishLoading style: MLNStyle) {
        main.applyLook(to: style)
        route.styleLoaded(style)
        addDots(to: style)
    }

    private func addDots(to style: MLNStyle) {
        guard !dots.isEmpty, style.source(withIdentifier: Self.dotsSource) == nil else { return }
        let features = dots.map { place -> MLNPointFeature in
            let feature = MLNPointFeature()
            feature.coordinate = CLLocationCoordinate2D(latitude: place.lat, longitude: place.lon)
            return feature
        }
        let source = MLNShapeSource(
            identifier: Self.dotsSource, shape: MLNShapeCollectionFeature(shapes: features), options: nil)
        style.addSource(source)
        let traits = UITraitCollection(userInterfaceStyle: main.dark ? .dark : .light)
        let layer = MLNCircleStyleLayer(identifier: Self.dotsSource, source: source)
        layer.circleRadius = NSExpression(forConstantValue: 6)
        layer.circleColor = NSExpression(forConstantValue: UIColor(ZG.Color.accent).resolvedColor(with: traits))
        layer.circleStrokeColor = NSExpression(
            forConstantValue: UIColor(ZG.Color.surface).resolvedColor(with: traits))
        layer.circleStrokeWidth = NSExpression(forConstantValue: 2)
        style.addLayer(layer)
    }

    func mapView(_ mapView: MLNMapView, regionWillChangeWith reason: MLNCameraChangeReason, animated: Bool) {
        guard reason.isByHand else { return }
        moved = true
        if choosing { choice.drag() }
    }

    func mapView(_ mapView: MLNMapView, regionDidChangeWith reason: MLNCameraChangeReason, animated: Bool) {
        guard choosing, let own else { return }
        let at = under
        choice.pin(metresFromOwn: own.distance(from: CLLocation(latitude: at.latitude, longitude: at.longitude)))
    }

    func mapView(_ mapView: MLNMapView, viewFor annotation: MLNAnnotation) -> MLNAnnotationView? {
        if annotation is MLNUserLocation {
            return HeadingDotView(reuseIdentifier: HeadingDotView.reuseIdentifier)
        }
        return PinAnnotationView(reuseIdentifier: PinAnnotationView.reuseIdentifier)
    }

    func mapView(_ mapView: MLNMapView, didFailToLoadImage imageName: String) -> UIImage? {
        Icons.image(named: imageName)
    }
}

// MARK: - The views of the map

/// Holds the map and the fixed pin over its middle, and tells when their size is known.
final class MessageMapContainer: UIView {
    var onLayout: (() -> Void)?
    private let mapView: MLNMapView
    private let pin: MapPinView?

    init(mapView: MLNMapView, pinned: Bool) {
        self.mapView = mapView
        pin = pinned ? MapPinView() : nil
        super.init(frame: .zero)
        addSubview(mapView)
        if let pin {
            pin.isAccessibilityElement = true
            pin.accessibilityLabel = MessageTexts.pin
            pin.accessibilityIdentifier = "point-pin"
            addSubview(pin)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        mapView.frame = bounds
        // Only in its own layout the map learns its size, which fitting needs.
        mapView.layoutIfNeeded()
        pin?.center = CGPoint(x: bounds.midX, y: bounds.midY + MapPinView.offset)
        onLayout?()
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        setNeedsLayout()
    }
}

/// A pin in the accent; its tip is the place.
private final class MapPinView: UIView {
    static let size = CGSize(width: 40, height: 52)
    /// From the place to the middle of the view, downwards.
    static let offset: CGFloat = size.height / 2 - 51

    init() {
        super.init(frame: CGRect(origin: .zero, size: Self.size))
        isOpaque = false
        isUserInteractionEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    override func draw(_ rect: CGRect) {
        let drop = UIBezierPath()
        drop.move(to: CGPoint(x: 20, y: 51))
        drop.addCurve(
            to: CGPoint(x: 3, y: 19), controlPoint1: CGPoint(x: 17, y: 41), controlPoint2: CGPoint(x: 3, y: 34))
        drop.addArc(withCenter: CGPoint(x: 20, y: 19), radius: 17, startAngle: .pi, endAngle: 0, clockwise: true)
        drop.addCurve(
            to: CGPoint(x: 20, y: 51), controlPoint1: CGPoint(x: 37, y: 34), controlPoint2: CGPoint(x: 23, y: 41))
        drop.close()
        drop.lineWidth = 2
        UIColor(ZG.Color.accent).setFill()
        UIColor(ZG.Color.surface).setStroke()
        drop.fill()
        drop.stroke()
        UIColor(ZG.Color.surface).setFill()
        UIBezierPath(ovalIn: CGRect(x: 14, y: 13, width: 12, height: 12)).fill()
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        setNeedsDisplay()
    }
}

/// The pin at a point that is looked at.
private final class PinAnnotationView: MLNAnnotationView {
    static let reuseIdentifier = "message-pin"

    override init(reuseIdentifier: String?) {
        super.init(reuseIdentifier: reuseIdentifier)
        bounds = CGRect(origin: .zero, size: MapPinView.size)
        addSubview(MapPinView())
        centerOffset = CGVector(dx: 0, dy: MapPinView.offset)
        isUserInteractionEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }
}

private struct MessageMapView: UIViewRepresentable {
    let map: MessageMap

    func makeUIView(context: Context) -> MessageMapContainer {
        map.view
    }

    func updateUIView(_ view: MessageMapContainer, context: Context) {}
}

// MARK: - The page

/// The map over a conversation. Looking: what came, and below it what can be done with
/// it. Choosing: the map moves under a fixed pin, and "Senden" sends what stands there.
struct MessageMapPage: View {
    @ObservedObject var messages: MessagesController
    /// The name of the other, on the way back.
    let name: String
    let mode: MessageMapMode
    /// The draft, which goes with a point.
    let text: String
    /// A button below what is looked at.
    let perform: (AttachmentCard.Action, MessageInfo) -> Void
    /// Sends a point and answers with what was not sent.
    let send: (_ list: [MessageAttachment], _ done: @escaping ([MessageAttachment]) -> Void) -> Void
    let close: () -> Void
    @StateObject private var map: MessageMap
    @FocusState private var typing: Bool
    @Environment(\.verticalSizeClass) private var heightClass

    init(
        messages: MessagesController, main: MapController, name: String, mode: MessageMapMode, text: String,
        perform: @escaping (AttachmentCard.Action, MessageInfo) -> Void,
        send: @escaping (_ list: [MessageAttachment], _ done: @escaping ([MessageAttachment]) -> Void) -> Void,
        close: @escaping () -> Void
    ) {
        self.messages = messages
        self.name = name
        self.mode = mode
        self.text = text
        self.perform = perform
        self.send = send
        self.close = close
        _map = StateObject(wrappedValue: MessageMap(main: main, mode: mode))
    }

    /// An iPhone on its side.
    private var low: Bool { heightClass == .compact }

    /// The keyboard leaves about 170 points there: room for the bar of the live position and
    /// for one row with the field and "Senden".
    private var tight: Bool { low && typing }

    /// A point is being sent: the page stays until that ended.
    private var locked: Bool {
        guard case .choose = mode else { return false }
        return messages.attaching
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            MessageMapView(map: map)
                .ignoresSafeArea()
            panels
                .frame(maxWidth: low ? MapMargins.lowPanelWidth : 480)
                .padding(.horizontal, ZG.Space.s4)
                .padding(.vertical, ZG.Space.s2)
                .frame(maxWidth: .infinity, alignment: low ? .leading : .center)
        }
        .onAppear { map.start() }
        .onDisappear { map.stop() }
    }

    private var panels: some View {
        VStack(spacing: ZG.Space.s2) {
            if !tight { top }
            bar
            if !tight { hints }
            Spacer(minLength: 0)
            bottom
        }
        .dynamicTypeSize(...(tight ? DynamicTypeSize.large : .accessibility5))
    }

    /// The bar of the own live position; what is looked at keeps clear of it.
    private var bar: some View {
        LiveStrip()
            .background(GeometryReader { geometry in
                let height = geometry.size.height
                Color.clear
                    .onAppear { map.setBar(height) }
                    .onChange(of: height) { map.setBar($0) }
                    .onDisappear { map.setBar(0) }
            })
    }

    // MARK: Above

    private var top: some View {
        VStack(alignment: .leading, spacing: 2) {
            Button(action: close) {
                HStack(spacing: ZG.Space.s1) {
                    Image(systemName: "chevron.left")
                        .accessibilityHidden(true)
                    Text(verbatim: name)
                        .lineLimit(1)
                }
                .foregroundStyle(ZG.Color.accent)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(locked)
            .opacity(locked ? 0.4 : 1)
            .accessibilityIdentifier("message-map-back")
            Text(verbatim: title)
                .font(.headline)
                .foregroundStyle(ZG.Color.text)
                .fixedSize(horizontal: false, vertical: true)
            if !facts.isEmpty {
                Text(verbatim: facts)
                    .font(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(ZG.Color.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, ZG.Space.s3)
        .padding(.top, ZG.Space.s1)
        .padding(.bottom, ZG.Space.s3)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
    }

    /// The message looked at, as the conversation has it now: taking it over changes it.
    private var looked: MessageInfo? {
        guard case .look(let look) = mode else { return nil }
        return messages.messages.first { $0.id == look.id } ?? look.message
    }

    private var title: String {
        guard let message = looked, let attachment = message.attachment else { return map.choice.title }
        return MessageTexts.previewTitle(attachment, name: name, fromMe: message.fromMe)
    }

    private var facts: String {
        looked?.attachment.map { MessageTexts.facts($0) } ?? ""
    }

    @ViewBuilder private var hints: some View {
        if messages.message != nil {
            MessagesNotice(messages: messages)
                .modifier(MapHintPanel())
        }
        if let message = map.message {
            Text(message)
                .font(.callout)
                .foregroundStyle(ZG.Color.danger)
                .modifier(MapHintPanel())
        }
        if map.choice.searching {
            HStack(spacing: ZG.Space.s2) {
                ProgressView()
                Text(MessageTexts.locating)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.text)
            }
            .modifier(MapHintPanel())
        } else if map.choice.unknown {
            Text(MessageTexts.notLocated)
                .font(.callout)
                .foregroundStyle(ZG.Color.text)
                .modifier(MapHintPanel())
        }
    }

    // MARK: Below

    @ViewBuilder private var bottom: some View {
        if let message = looked {
            if let button = AttachmentCard.mapButton(message) {
                Button {
                    perform(button.action, message)
                } label: {
                    Text(button.title)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(ZGButtonStyle(.primary))
                .accessibilityIdentifier("message-map-action")
                .padding(ZG.Space.s3)
                .panelBackground(in: RoundedRectangle(cornerRadius: 12))
            }
        } else {
            chooser
        }
    }

    private var chooser: some View {
        // The same field in both: another one would lose the keyboard.
        let layout = tight
            ? AnyLayout(HStackLayout(spacing: ZG.Space.s2))
            : AnyLayout(VStackLayout(alignment: .leading, spacing: ZG.Space.s2))
        return layout {
            if !tight {
                Text(MessageTexts.pointName)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityHidden(true)
            }
            TextField(
                MessageTexts.pointName,
                text: Binding(get: { map.choice.name }, set: { map.type($0) }))
                .focused($typing)
                .submitLabel(.done)
                .padding(.horizontal, ZG.Space.s3)
                .frame(minHeight: 44)
                .background(ZG.Color.surface, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(ZG.Color.line, lineWidth: 1))
                .accessibilityIdentifier("point-name")
            if !tight { TextGoesAlong(text: text) }
            SendButton(
                sending: messages.attaching, enabled: true, identifier: "point-send", send: sendPoint)
        }
        .padding(ZG.Space.s3)
        .panelBackground(in: RoundedRectangle(cornerRadius: 12))
    }

    private func sendPoint() {
        typing = false
        send([.point(map.point)]) { notSent in
            if notSent.isEmpty { close() }
        }
    }
}

/// A line over the map, as wide as the panels.
private struct MapHintPanel: ViewModifier {
    func body(content: Content) -> some View {
        content
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(ZG.Space.s3)
            .panelBackground(in: RoundedRectangle(cornerRadius: 12))
    }
}
