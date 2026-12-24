import UIKit

extension UIColor {
    static let deskwingBlue = UIColor(red: 0.11, green: 0.31, blue: 0.85, alpha: 1)
    static let deskwingOrange = UIColor(red: 0.98, green: 0.57, blue: 0.24, alpha: 1)
}

extension UIButton.Configuration {
    static func glassy(prominent: Bool) -> UIButton.Configuration {
        var configuration: UIButton.Configuration
        if #available(iOS 26.0, *), hasSystemGlass {
            configuration = prominent ? .prominentGlass() : .glass()
        } else {
            configuration = .filled()
            configuration.baseBackgroundColor = UIColor(white: 1, alpha: 0.18)
            configuration.background.strokeColor = UIColor(white: 1, alpha: 0.5)
            configuration.background.strokeWidth = 1
        }
        configuration.cornerStyle = .capsule
        configuration.buttonSize = .large
        if prominent {
            configuration.baseBackgroundColor = .deskwingOrange
            configuration.baseForegroundColor = UIColor(red: 0.16, green: 0.07, blue: 0.01, alpha: 1)
        } else {
            configuration.baseForegroundColor = .white
        }
        return configuration
    }
}

/// Whether the glass of iPadOS 26 is used. Older iPads get a drawn one.
private var hasSystemGlass: Bool {
    #if DEBUG
        // Launch argument, to see what older iPads show: -DeskwingDrawnGlass YES
        if UserDefaults.standard.bool(forKey: "DeskwingDrawnGlass") { return false }
    #endif
    if #available(iOS 26.0, *) { return true }
    return false
}

/// A rounded piece of Liquid Glass.
final class GlassView: UIVisualEffectView {
    init(radius: CGFloat) {
        super.init(effect: nil)
        if #available(iOS 26.0, *), hasSystemGlass {
            effect = UIGlassEffect(style: .regular)
            cornerConfiguration = .corners(radius: .fixed(Double(radius)))
        } else {
            effect = UIBlurEffect(style: .systemUltraThinMaterialLight)
            layer.cornerRadius = radius
            layer.cornerCurve = .continuous
            clipsToBounds = true
            let drawing = DrawnGlassView(radius: radius)
            drawing.frame = contentView.bounds
            drawing.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            contentView.addSubview(drawing)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }
}

/// Tint and reflections of the glass before iPadOS 26: light enters by the
/// top left corner, and leaves by the opposite one.
private final class DrawnGlassView: UIView {
    private let radius: CGFloat
    private let tint = CAGradientLayer()
    private let rim = CAGradientLayer()
    private let rimShape = CAShapeLayer()

    init(radius: CGFloat) {
        self.radius = radius
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        // Dark enough for white text, whatever the PC shows behind.
        tint.colors = [
            UIColor(red: 0.2, green: 0.36, blue: 0.86, alpha: 0.62).cgColor,
            UIColor(red: 0.06, green: 0.15, blue: 0.48, alpha: 0.74).cgColor,
        ]
        let white = { UIColor(white: 1, alpha: $0).cgColor }
        rim.colors = [white(0.95), white(0.12), white(0.12), white(0.7)]
        rim.locations = [0, 0.35, 0.68, 1]
        for gradient in [tint, rim] {
            gradient.startPoint = .zero
            gradient.endPoint = CGPoint(x: 1, y: 1)
            layer.addSublayer(gradient)
        }
        rimShape.fillColor = nil
        rimShape.strokeColor = UIColor.white.cgColor
        // Half of it is outside, and clipped.
        rimShape.lineWidth = 3
        rim.mask = rimShape
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        tint.frame = bounds
        rim.frame = bounds
        rimShape.path = UIBezierPath(roundedRect: bounds, cornerRadius: radius).cgPath
        CATransaction.commit()
    }
}

/// The USB cable, larger than life, on the colours of the PC app.
final class WallpaperView: UIView {
    private let sky = CAGradientLayer()
    private let glow = CAGradientLayer()
    private let shadow = CAShapeLayer()
    private let cable = CAGradientLayer()
    private let cableShape = CAShapeLayer()
    private let shine = CAShapeLayer()

    override init(frame: CGRect) {
        super.init(frame: frame)
        sky.colors = [
            UIColor(red: 0.23, green: 0.45, blue: 0.94, alpha: 1).cgColor,
            UIColor.deskwingBlue.cgColor,
            UIColor(red: 0.07, green: 0.17, blue: 0.52, alpha: 1).cgColor,
        ]
        sky.endPoint = CGPoint(x: 0.6, y: 1)

        glow.type = .radial
        glow.colors = [
            UIColor.deskwingOrange.cgColor, UIColor.deskwingOrange.withAlphaComponent(0).cgColor,
        ]
        glow.startPoint = CGPoint(x: 0.5, y: 0.5)
        glow.endPoint = CGPoint(x: 1, y: 1)

        cable.colors = [
            UIColor(red: 0.5, green: 0.69, blue: 1, alpha: 1).cgColor,
            UIColor(red: 0.86, green: 0.91, blue: 1, alpha: 1).cgColor,
            UIColor(red: 1, green: 0.71, blue: 0.46, alpha: 1).cgColor,
        ]
        cable.startPoint = CGPoint(x: 0, y: 1)
        cable.endPoint = CGPoint(x: 1, y: 0)
        cable.mask = cableShape

        for line in [shadow, cableShape, shine] {
            line.fillColor = nil
            line.strokeColor = UIColor.white.cgColor
            line.lineCap = .round
        }
        shadow.strokeColor = UIColor(red: 0.04, green: 0.12, blue: 0.4, alpha: 0.35).cgColor
        shine.strokeColor = UIColor.white.withAlphaComponent(0.55).cgColor
        [sky, glow, shadow, cable, shine].forEach(layer.addSublayer)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let (width, height) = (bounds.width, bounds.height)
        // Same drawing as in the PC app, which is 1000 by 780.
        func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: x / 1000 * width, y: y / 780 * height)
        }
        let path = UIBezierPath()
        path.move(to: point(-60, 730))
        path.addCurve(
            to: point(500, 560), controlPoint1: point(260, 830), controlPoint2: point(380, 660))
        path.addCurve(
            to: point(830, 390), controlPoint1: point(620, 460), controlPoint2: point(690, 300))
        path.addCurve(
            to: point(700, 650), controlPoint1: point(970, 480), controlPoint2: point(900, 690))
        path.addCurve(
            to: point(1060, 90), controlPoint1: point(500, 610), controlPoint2: point(640, 200))

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        sky.frame = bounds
        cable.frame = bounds
        glow.frame = CGRect(x: width * 0.55, y: -height * 0.5, width: width * 0.8, height: width * 0.8)
        let thickness = height * 0.055
        for line in [shadow, cableShape, shine] {
            line.path = path.cgPath
            line.lineWidth = thickness
        }
        shadow.setAffineTransform(CGAffineTransform(translationX: 0, y: thickness * 0.4))
        shine.setAffineTransform(CGAffineTransform(translationX: -thickness * 0.1, y: -thickness * 0.27))
        shine.lineWidth = thickness * 0.17
        CATransaction.commit()
    }
}
