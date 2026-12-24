import UIKit

final class ScreenViewController: UIViewController {
    private let server = DeviceServer()
    private let screenView = ScreenView()
    private let waitingView = WaitingView()
    private let updateCard = UpdateCard()
    private var update: Update?
    private var checking = false
    /// Version of the protocol the PC speaks, while it is connected.
    private var pcVersion: UInt16?
    /// The person asked for the update before the PC was there to help.
    private var updateIsWaiting = false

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
        waitingView.frame = view.bounds
        waitingView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        waitingView.onCheck = { [weak self] in self?.checkForUpdate() }
        view.addSubview(waitingView)

        updateCard.isHidden = true
        updateCard.onInstall = { [weak self] in self?.installUpdate() }
        updateCard.onClose = { [weak self] in
            self?.updateIsWaiting = false
            self?.updateCard.isHidden = true
        }
        updateCard.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(updateCard)
        NSLayoutConstraint.activate([
            updateCard.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            updateCard.topAnchor.constraint(
                equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 20),
            updateCard.widthAnchor.constraint(lessThanOrEqualToConstant: 720),
            updateCard.widthAnchor.constraint(
                lessThanOrEqualTo: view.widthAnchor, constant: -48),
        ])

        server.delegate = self
        screenView.onTouches = { [weak self] in self?.server.send(.touch($0)) }
        screenView.onKeyframeNeeded = { [weak self] in self?.server.send(.keyframeRequest) }
    }

    func start() {
        loadViewIfNeeded()
        server.start()
        checkForUpdate()
    }

    func stop() {
        server.stop()
    }

    // MARK: Updates

    private func checkForUpdate() {
        guard !checking else { return }
        checking = true
        waitingView.show(.running)
        Task { @MainActor [weak self] in
            let result: Result<Update?, Error>
            do {
                result = .success(try await Update.check())
            } catch {
                result = .failure(error)
            }
            guard let self else { return }
            self.checking = false
            switch result {
            case let .success(update?):
                self.waitingView.show(.unknown)
                self.update = update
                // Keeps the instructions of an update already asked for.
                if !self.updateIsWaiting {
                    self.updateCard.show(
                        "La version \(update.version.text) de Deskwing est disponible.",
                        canInstall: true)
                }
            case .success(nil):
                self.waitingView.show(.upToDate)
            case .failure:
                self.waitingView.show(.failed)
            }
        }
    }

    /// iPadOS does not let an app replace itself: another one has to sign it,
    /// on this iPad or on the PC.
    private func installUpdate() {
        guard let update else { return }
        if let link = update.installLink {
            UIApplication.shared.open(link)
        } else if let pcVersion {
            requestUpdate(from: pcVersion)
        } else {
            updateIsWaiting = true
            updateCard.show(
                "Branche l'iPad au PC et lance Deskwing : la mise à jour s'y ouvrira toute seule.",
                canInstall: false)
        }
    }

    private func requestUpdate(from pcVersion: UInt16) {
        updateIsWaiting = false
        guard pcVersion >= Wire.updatesVersion else {
            updateCard.show("Mets d'abord Deskwing à jour sur le PC.", canInstall: false)
            return
        }
        server.send(.updateRequest)
        updateCard.show(
            "Termine sur le PC : dans Sideloadly, clique sur Start.", canInstall: false)
    }

    private func pcConnected(_ version: UInt16) {
        pcVersion = version
        if version >= Wire.updatesVersion {
            server.send(.appInfo(version: AppVersion.current.text))
        }
        if updateIsWaiting {
            requestUpdate(from: version)
        }
    }

    private func setStreaming(_ streaming: Bool) {
        waitingView.isHidden = streaming
        // Keep the screen on only while it is used as a monitor.
        UIApplication.shared.isIdleTimerDisabled = streaming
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
            setStreaming(true)
            pcConnected(config.version)
        case let .videoFrame(frame):
            screenView.show(frame)
            server.send(.frameAck(id: frame.id))
        }
    }

    func serverDidDisconnect(_ server: DeviceServer) {
        pcVersion = nil
        screenView.end()
        waitingView.show(.waiting)
        setStreaming(false)
    }

    func server(_ server: DeviceServer, didFailWith error: Error) {
        waitingView.show(.failed(error.localizedDescription))
        setStreaming(false)
    }
}
