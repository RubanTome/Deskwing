import Foundation
import Network

protocol DeviceServerDelegate: AnyObject {
    /// First message of the session, describing this iPad.
    func serverHello(_ server: DeviceServer) -> OutgoingMessage
    func server(_ server: DeviceServer, didReceive message: IncomingMessage)
    func serverDidDisconnect(_ server: DeviceServer)
    func server(_ server: DeviceServer, didFailWith error: Error)
}

/// Waits for the PC on the loopback interface, where Apple's USB service
/// delivers the tunnel. Nothing is reachable from the Wi-Fi network.
///
/// Everything, delegate calls included, happens on the main queue.
final class DeviceServer {
    weak var delegate: DeviceServerDelegate?

    private let port: UInt16
    private var listener: NWListener?
    private var connection: NWConnection?

    init(port: UInt16 = Wire.port) {
        self.port = port
    }

    func start() {
        guard listener == nil else { return }
        let options = NWProtocolTCP.Options()
        options.noDelay = true
        let parameters = NWParameters(tls: nil, tcp: options)
        parameters.allowLocalEndpointReuse = true
        parameters.requiredLocalEndpoint = .hostPort(
            host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port)!)
        do {
            let listener = try NWListener(using: parameters)
            listener.newConnectionHandler = { [weak self] in self?.accept($0) }
            listener.stateUpdateHandler = { [weak self] state in
                guard let self, case let .failed(error) = state else { return }
                self.stop()
                self.delegate?.server(self, didFailWith: error)
            }
            listener.start(queue: .main)
            self.listener = listener
        } catch {
            delegate?.server(self, didFailWith: error)
        }
    }

    func stop() {
        listener?.cancel()
        listener = nil
        disconnect()
    }

    func send(_ message: OutgoingMessage) {
        connection?.send(content: message.encoded(), completion: .idempotent)
    }

    /// The most recent connection wins: after a cable glitch, the PC can be
    /// back before the old connection is known to be dead.
    private func accept(_ connection: NWConnection) {
        disconnect()
        self.connection = connection
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            guard let self, let connection, connection === self.connection else { return }
            switch state {
            case .ready:
                if let hello = self.delegate?.serverHello(self) {
                    self.send(hello)
                }
                self.receivePrefix(from: connection)
            case .failed:
                self.disconnect()
            default:
                break
            }
        }
        connection.start(queue: .main)
    }

    private func disconnect() {
        guard let connection else { return }
        self.connection = nil
        connection.cancel()
        delegate?.serverDidDisconnect(self)
    }

    private func receivePrefix(from connection: NWConnection) {
        receive(Wire.prefixLength, from: connection) { [weak self] prefix in
            let length = prefix.reduce(0) { $0 << 8 | Int($1) }
            guard length > 0, length <= Wire.maxBodyLength else {
                self?.disconnect()
                return
            }
            self?.receiveBody(length, from: connection)
        }
    }

    private func receiveBody(_ length: Int, from connection: NWConnection) {
        receive(length, from: connection) { [weak self] body in
            guard let self else { return }
            guard let message = try? IncomingMessage(body: body) else {
                self.disconnect()
                return
            }
            self.delegate?.server(self, didReceive: message)
            self.receivePrefix(from: connection)
        }
    }

    private func receive(
        _ length: Int, from connection: NWConnection, then handle: @escaping (Data) -> Void
    ) {
        connection.receive(minimumIncompleteLength: length, maximumLength: length) {
            [weak self] data, _, _, _ in
            guard let self, connection === self.connection else { return }
            if let data, data.count == length {
                handle(data)
            } else {
                self.disconnect()
            }
        }
    }
}
