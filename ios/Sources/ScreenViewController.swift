import UIKit

final class ScreenViewController: UIViewController {
    private let server = DeviceServer()
    private let screenView = ScreenView()
    private let waitingView = WaitingView()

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
        view.addSubview(waitingView)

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
        case let .videoFrame(frame):
            screenView.show(frame)
            server.send(.frameAck(id: frame.id))
        }
    }

    func serverDidDisconnect(_ server: DeviceServer) {
        screenView.end()
        waitingView.show(.waiting)
        setStreaming(false)
    }

    func server(_ server: DeviceServer, didFailWith error: Error) {
        waitingView.show(.failed(error.localizedDescription))
        setStreaming(false)
    }
}
