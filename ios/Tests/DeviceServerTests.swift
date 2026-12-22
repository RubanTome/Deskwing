import Network
import XCTest

@testable import Deskwing

/// Plays the PC against the real server, over a real socket.
final class DeviceServerTests: XCTestCase, DeviceServerDelegate {
    // The app hosting the tests already uses the default port.
    private static let port: UInt16 = 17891

    private let received = XCTestExpectation(description: "message received")
    private let disconnected = XCTestExpectation(description: "disconnection noticed")
    private var message: IncomingMessage?

    func testSession() {
        let server = DeviceServer(port: Self.port)
        server.delegate = self
        server.start()
        defer { server.stop() }

        let greeted = expectation(description: "hello received")
        let pc = NWConnection(
            host: "127.0.0.1", port: NWEndpoint.Port(rawValue: Self.port)!, using: .tcp)
        pc.start(queue: .main)
        pc.receive(minimumIncompleteLength: 12, maximumLength: 12) { data, _, _, _ in
            XCTAssertEqual(
                data, OutgoingMessage.hello(width: 2360, height: 1640, maxFPS: 60).encoded())
            greeted.fulfill()
        }
        wait(for: [greeted], timeout: 10)

        // Sent in two parts, as a cable may deliver it.
        let bytes = Data([0, 0, 0, 9, 0x02, 0, 1, 1, 0x07, 0x80, 0x04, 0x38, 60])
        pc.send(content: bytes.prefix(6), completion: .idempotent)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
            pc.send(content: bytes.dropFirst(6), completion: .idempotent)
        }
        wait(for: [received], timeout: 10)
        XCTAssertEqual(
            message, .streamConfig(StreamConfig(version: 1, width: 1920, height: 1080, fps: 60)))

        pc.cancel()
        wait(for: [disconnected], timeout: 10)
    }

    func serverHello(_ server: DeviceServer) -> OutgoingMessage {
        .hello(width: 2360, height: 1640, maxFPS: 60)
    }

    func server(_ server: DeviceServer, didReceive message: IncomingMessage) {
        self.message = message
        received.fulfill()
    }

    func serverDidDisconnect(_ server: DeviceServer) {
        disconnected.fulfill()
    }

    func server(_ server: DeviceServer, didFailWith error: Error) {
        XCTFail("server failed: \(error)")
    }
}
