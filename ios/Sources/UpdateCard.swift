import UIKit

/// Offers an update, above the picture of the PC or the waiting screen.
final class UpdateCard: UIView {
    var onInstall: (() -> Void)?
    var onClose: (() -> Void)?

    private let label = UILabel()
    private let installButton = UIButton(type: .system)
    private let closeButton = UIButton(type: .system)

    override init(frame: CGRect) {
        super.init(frame: frame)
        overrideUserInterfaceStyle = .dark

        label.font = .preferredFont(forTextStyle: .headline)
        label.textColor = .white
        label.numberOfLines = 0
        label.adjustsFontForContentSizeCategory = true

        var install = UIButton.Configuration.glassy(prominent: true)
        install.title = "Mettre à jour"
        installButton.configuration = install
        installButton.addAction(UIAction { [weak self] _ in self?.onInstall?() }, for: .touchUpInside)

        var close = UIButton.Configuration.glassy(prominent: false)
        close.image = UIImage(systemName: "xmark")
        closeButton.configuration = close
        closeButton.accessibilityLabel = "Plus tard"
        closeButton.addAction(UIAction { [weak self] _ in self?.onClose?() }, for: .touchUpInside)

        for button in [installButton, closeButton] {
            button.setContentCompressionResistancePriority(.required, for: .horizontal)
            button.setContentHuggingPriority(.required, for: .horizontal)
        }
        let stack = UIStackView(arrangedSubviews: [label, installButton, closeButton])
        stack.alignment = .center
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false

        let glass = GlassView(radius: 32)
        glass.frame = bounds
        glass.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        glass.contentView.addSubview(stack)
        addSubview(glass)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: glass.contentView.topAnchor, constant: 12),
            stack.bottomAnchor.constraint(equalTo: glass.contentView.bottomAnchor, constant: -12),
            stack.leadingAnchor.constraint(equalTo: glass.contentView.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(equalTo: glass.contentView.trailingAnchor, constant: -14),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    func show(_ text: String, canInstall: Bool) {
        label.text = text
        installButton.isHidden = !canInstall
        isHidden = false
    }

    // Fingers on the card are not for the PC, which is behind it.
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {}
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {}
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {}
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {}
}
