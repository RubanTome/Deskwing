import UIKit

final class ScreenViewController: UIViewController {
    private static let waitingText = """
        En attente du PC

        Branche l'iPad en USB et lance Deskwing sur le PC.
        """

    private let server = DeviceServer()
    private let screenView = ScreenView()
    private let statusLabel = UILabel()

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    // Windows has its own controls along the edges, such as the taskbar.
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .all }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func loadView() {
        view = screenView
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        statusLabel.text = Self.waitingText
        statusLabel.textColor = .white
        statusLabel.font = .preferredFont(forTextStyle: .title2)
        statusLabel.numberOfLines = 0
        statusLabel.textAlignment = .center
        statusLabel.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(statusLabel)
        NSLayoutConstraint.activate([
            statusLabel.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            statusLabel.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            statusLabel.widthAnchor.constraint(lessThanOrEqualTo: view.widthAnchor, multiplier: 0.8),
        ])

        server.delegate = self
        screenView.onTouches = { [weak self] in self?.server.send(.touch($0)) }
        screenView.onKeyframeNeeded = { [weak self] in self?.server.send(.keyframeRequest) }
    }

    func start() {
        loadViewIfNeeded()
        server.start()
    }

    func stop() {
        server.stop()
    }

    private func showStatus(_ text: String?) {
        statusLabel.text = text
        statusLabel.isHidden = text == nil
        // Keep the screen on only while it is used as a monitor.
        UIApplication.shared.isIdleTimerDisabled = text == nil
    }
}

extension ScreenViewController: DeviceServerDelegate {
    func serverHello(_ server: DeviceServer) -> OutgoingMessage {
        let screen = view.window?.screen ?? .main
        let pixels = screen.nativeBounds.size
        return .hello(
            width: UInt16(max(pixels.width, pixels.height)),
            height: UInt16(min(pixels.width, pixels.height)),
            maxFPS: UInt8(clamping: screen.maximumFramesPerSecond)
        )
    }

    func server(_ server: DeviceServer, didReceive message: IncomingMessage) {
        switch message {
        case let .streamConfig(config):
            screenView.begin(config)
            showStatus(nil)
        case let .videoFrame(frame):
            screenView.show(frame)
            server.send(.frameAck(id: frame.id))
        }
    }

    func serverDidDisconnect(_ server: DeviceServer) {
        screenView.end()
        showStatus(Self.waitingText)
    }

    func server(_ server: DeviceServer, didFailWith error: Error) {
        showStatus("Deskwing ne peut pas démarrer : \(error.localizedDescription)")
    }
}
