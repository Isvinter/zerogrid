import MapLibre
import SwiftUI
import UIKit

/// The own position on the map: a dot in the accent with a white rim and, while
/// the compass is reliable, a cone towards where the iPhone points. Replaces
/// MapLibre's dot and its circle of accuracy; the accuracy shows beside the
/// location button.
final class HeadingDotView: MLNUserLocationAnnotationView {
    static let reuseIdentifier = "heading-dot"
    /// The dot in the accent, in points; the white rim lies around it.
    private static let dotSize: CGFloat = 18
    private static let rim: CGFloat = 3
    /// The opening of the cone, in degrees, and its length from the middle, in points.
    private static let coneAngle: CGFloat = 60
    private static let coneLength: CGFloat = 46
    private static let coneOpacity: CGFloat = 0.35

    private let cone = CAShapeLayer()
    private let dot = CAShapeLayer()

    /// Where the iPhone points, in degrees from north; nil draws no cone.
    var heading: Double? {
        didSet { turn() }
    }

    override init(reuseIdentifier: String?) {
        super.init(reuseIdentifier: reuseIdentifier)
        let side = Self.dotSize + 2 * Self.rim
        bounds = CGRect(x: 0, y: 0, width: side, height: side)
        let middle = CGPoint(x: side / 2, y: side / 2)

        // Drawn beyond the bounds, so that only the dot takes the room of the view.
        cone.frame = bounds
        let half = Self.coneAngle / 2 * .pi / 180
        let fan = UIBezierPath()
        fan.move(to: middle)
        // Upwards (-90°) is north on a map that is not turned.
        fan.addArc(
            withCenter: middle, radius: Self.coneLength, startAngle: -.pi / 2 - half, endAngle: -.pi / 2 + half,
            clockwise: true)
        fan.close()
        cone.path = fan.cgPath
        cone.isHidden = true
        layer.addSublayer(cone)

        // The stroke lies half inside the path: the rim ends at the edge of the view.
        dot.frame = bounds
        let radius = (Self.dotSize + Self.rim) / 2
        dot.path = UIBezierPath(arcCenter: middle, radius: radius, startAngle: 0, endAngle: 2 * .pi, clockwise: true)
            .cgPath
        dot.lineWidth = Self.rim
        dot.strokeColor = UIColor.white.cgColor
        dot.shadowColor = UIColor.black.cgColor
        dot.shadowOpacity = 0.3
        dot.shadowRadius = 1.5
        dot.shadowOffset = CGSize(width: 0, height: 1)
        layer.addSublayer(dot)

        isUserInteractionEnabled = false
        applyColours()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    /// Called by the map when the position or the camera changes.
    override func update() {
        super.update()
        turn()
    }

    /// Turns the cone to the heading on the map as it is turned now; hides it without a heading.
    func turn() {
        guard let heading else {
            cone.isHidden = true
            return
        }
        let degrees = HeadingCone.rotation(heading: heading, mapDirection: mapView?.direction ?? 0)
        // Follows the compass and the map at once, without the layer's own animation.
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cone.setAffineTransform(CGAffineTransform(rotationAngle: CGFloat(degrees) * .pi / 180))
        cone.isHidden = false
        CATransaction.commit()
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        applyColours()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        applyColours()
    }

    /// The accent of the light or the dark look, as the map is shown.
    private func applyColours() {
        let accent = UIColor(ZG.Color.accent).resolvedColor(with: traitCollection)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        dot.fillColor = accent.cgColor
        cone.fillColor = accent.withAlphaComponent(Self.coneOpacity).cgColor
        CATransaction.commit()
    }
}
