import UIKit

/// What the iPad shows until the PC sends its picture.
final class WaitingView: UIView {
    enum Status {
        case waiting
        case failed(String)
    }

    private let titleLabel = UILabel()
    private let detailLabel = UILabel()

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

        let versionLabel = UILabel()
        versionLabel.text = "Deskwing \(AppVersion.current)"
        versionLabel.font = .preferredFont(forTextStyle: .footnote)
        versionLabel.textColor = UIColor.white.withAlphaComponent(0.8)
        versionLabel.translatesAutoresizingMaskIntoConstraints = false
        addSubview(versionLabel)

        NSLayoutConstraint.activate([
            card.centerXAnchor.constraint(equalTo: centerXAnchor),
            card.centerYAnchor.constraint(equalTo: centerYAnchor),
            card.widthAnchor.constraint(equalToConstant: 540),
            stack.topAnchor.constraint(equalTo: card.contentView.topAnchor, constant: 44),
            stack.bottomAnchor.constraint(equalTo: card.contentView.bottomAnchor, constant: -44),
            stack.leadingAnchor.constraint(equalTo: card.contentView.leadingAnchor, constant: 48),
            stack.trailingAnchor.constraint(equalTo: card.contentView.trailingAnchor, constant: -48),
            versionLabel.centerXAnchor.constraint(equalTo: centerXAnchor),
            versionLabel.bottomAnchor.constraint(
                equalTo: safeAreaLayoutGuide.bottomAnchor, constant: -16),
        ])
        show(.waiting)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    func show(_ status: Status) {
        switch status {
        case .waiting:
            titleLabel.text = "En attente du PC"
            detailLabel.text = "Branche l'iPad en USB et lance Deskwing sur le PC."
        case let .failed(reason):
            titleLabel.text = "Deskwing ne peut pas démarrer"
            detailLabel.text = reason
        }
    }
}
