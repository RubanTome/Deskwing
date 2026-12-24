import UIKit

/// What the iPad shows until the PC sends its picture.
final class WaitingView: UIView {
    enum Check {
        case unknown, running, upToDate, failed
    }

    enum Status {
        case waiting
        case failed(String)
    }

    var onCheck: (() -> Void)?

    private let titleLabel = UILabel()
    private let detailLabel = UILabel()
    private let versionLabel = UILabel()
    private let checkButton = UIButton(type: .system)

    override init(frame: CGRect) {
        super.init(frame: frame)
        // The wallpaper is dark enough for white text in every appearance.
        overrideUserInterfaceStyle = .dark

        let wallpaper = WallpaperView(frame: bounds)
        wallpaper.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(wallpaper)

        let symbol = UIImageView(
            image: UIImage(
                systemName: "laptopcomputer.and.ipad",
                withConfiguration: UIImage.SymbolConfiguration(pointSize: 60, weight: .regular)))
        symbol.tintColor = .white
        symbol.contentMode = .scaleAspectFit

        titleLabel.font = UIFontMetrics(forTextStyle: .largeTitle)
            .scaledFont(for: .systemFont(ofSize: 38, weight: .semibold))
        detailLabel.font = .preferredFont(forTextStyle: .title3)
        for label in [titleLabel, detailLabel] {
            label.textColor = .white
            label.textAlignment = .center
            label.numberOfLines = 0
            label.adjustsFontForContentSizeCategory = true
        }

        let stack = UIStackView(arrangedSubviews: [symbol, titleLabel, detailLabel])
        stack.axis = .vertical
        stack.spacing = 12
        stack.setCustomSpacing(22, after: symbol)
        stack.translatesAutoresizingMaskIntoConstraints = false

        let card = GlassView(radius: 44)
        card.translatesAutoresizingMaskIntoConstraints = false
        card.contentView.addSubview(stack)
        addSubview(card)

        versionLabel.font = .preferredFont(forTextStyle: .footnote)
        versionLabel.textColor = .white
        var check = UIButton.Configuration.glassy(prominent: false)
        check.title = "Rechercher les mises à jour"
        check.buttonSize = .medium
        checkButton.configuration = check
        checkButton.addAction(UIAction { [weak self] _ in self?.onCheck?() }, for: .touchUpInside)
        let footer = UIStackView(arrangedSubviews: [versionLabel, checkButton])
        footer.alignment = .center
        footer.spacing = 16
        footer.translatesAutoresizingMaskIntoConstraints = false
        addSubview(footer)

        NSLayoutConstraint.activate([
            card.centerXAnchor.constraint(equalTo: centerXAnchor),
            card.centerYAnchor.constraint(equalTo: centerYAnchor),
            card.widthAnchor.constraint(equalToConstant: 540),
            stack.topAnchor.constraint(equalTo: card.contentView.topAnchor, constant: 44),
            stack.bottomAnchor.constraint(equalTo: card.contentView.bottomAnchor, constant: -44),
            stack.leadingAnchor.constraint(equalTo: card.contentView.leadingAnchor, constant: 48),
            stack.trailingAnchor.constraint(equalTo: card.contentView.trailingAnchor, constant: -48),
            footer.centerXAnchor.constraint(equalTo: centerXAnchor),
            footer.bottomAnchor.constraint(
                equalTo: safeAreaLayoutGuide.bottomAnchor, constant: -16),
        ])
        show(.waiting)
        show(.unknown)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    func show(_ status: Status) {
        switch status {
        case .waiting:
            titleLabel.text = "En attente du PC"
            detailLabel.text = "Branche l'iPad en USB\net lance Deskwing sur le PC."
        case let .failed(reason):
            titleLabel.text = "Deskwing ne peut pas démarrer"
            detailLabel.text = reason
        }
    }

    func show(_ check: Check) {
        let version = "Deskwing \(AppVersion.current.text)"
        switch check {
        case .unknown: versionLabel.text = version
        case .running: versionLabel.text = "\(version) : recherche en cours…"
        case .upToDate: versionLabel.text = "\(version) est à jour."
        case .failed: versionLabel.text = "\(version) : recherche impossible sans internet."
        }
        checkButton.isEnabled = check != .running
    }
}
